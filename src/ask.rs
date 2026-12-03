//! `slm-router ask`: send one question to a running router, print the answer as it streams in,
//! then its route.
//! It replaces a pasted shell helper and works in any terminal, PowerShell 5.1 included.

use serde_json::{Value, json};
use std::io::Write;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

/// The URL that reaches a router bound to `bind`. An any-address bind (`0.0.0.0`, `[::]`) is
/// reached on loopback, because Windows cannot connect to the any-address.
pub fn url_from_bind(bind: &str) -> String {
    match bind.parse::<SocketAddr>() {
        Ok(mut a) => {
            if a.ip().is_unspecified() {
                a.set_ip(match a {
                    SocketAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
                    SocketAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
                });
            }
            format!("http://{a}")
        }
        Err(_) => format!("http://{bind}"),
    }
}

/// Said when `ask` answers through a router of its own because none is running.
pub const NO_ROUTER: &str = "no router is running, so this answer comes from one started just for this \
     question (it loads the model first). `slm-router start` keeps one running in the background.";

/// Whether anything accepts connections where a router bound to `bind` would be reached.
pub fn reachable(bind: &str) -> bool {
    let url = url_from_bind(bind);
    let addr = url.trim_start_matches("http://").parse::<SocketAddr>();
    addr.is_ok_and(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(500)).is_ok())
}

/// Ask the router at `url` one question. `model` is `auto`, `local`, `cloud` or a tier name.
/// The answer goes to `out` as it streams in, then `tier=… reason=… failed_over=… <secs> s`.
pub async fn ask(
    url: &str,
    key: Option<&str>,
    text: &str,
    model: &str,
    session: Option<&str>,
    out: &mut impl Write,
) -> Result<(), String> {
    let base = url.trim_end_matches('/').trim_end_matches("/v1");
    // The router is usually on this machine; a proxy setting must not send it elsewhere.
    // No overall timeout: a big local model can take minutes, and the router enforces its own.
    let c = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("cannot start an HTTP client: {e}"))?;
    let body = json!({"model": format!("slm-router/{model}"), "stream": true,
        "messages": [{"role": "user", "content": text}]});
    let mut req = c.post(format!("{base}/v1/chat/completions")).json(&body);
    if let Some(k) = key {
        req = req.bearer_auth(k);
    }
    if let Some(s) = session {
        req = req.header("x-session-id", s);
    }
    let started = Instant::now();
    let mut resp = req.send().await.map_err(|e| match e.is_connect() {
        true => format!("no router answers at {base}; start it with: slm-router start"),
        false => format!("cannot reach the router at {base}: {e}"),
    })?;
    let status = resp.status().as_u16();
    let header = |n: &str| {
        let v = resp.headers().get(n).and_then(|v| v.to_str().ok());
        v.unwrap_or("?").to_string()
    };
    let (tier, reason) = (header("x-slm-router-tier"), header("x-slm-router-reason"));
    let sse = header("content-type").starts_with("text/event-stream");
    let broke = |e: reqwest::Error| format!("the router's reply broke off: {e}");
    if status != 200 {
        let text = resp.text().await.map_err(broke)?;
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let msg = v["error"]["message"].as_str().unwrap_or(text.trim());
        return Err(format!("HTTP {status}: {msg}"));
    }
    let mut shown = Shown::default();
    if sse {
        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(broke)? {
            buf.extend_from_slice(&chunk);
            while let Some(i) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim().strip_prefix("data:").map(str::trim) else {
                    continue;
                };
                let v: Value = serde_json::from_str(data).unwrap_or(Value::Null);
                if let Some(m) = v["error"]["message"].as_str() {
                    shown.end(out);
                    return Err(format!("the answer broke off: {m}"));
                }
                shown.delta(out, &v["choices"][0]["delta"]);
                shown.cut |= v["choices"][0]["finish_reason"] == "length";
            }
        }
    } else {
        // An upstream may answer a streamed request with one JSON body; show that as it is.
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        shown.text(
            out,
            v["choices"][0]["message"]["content"].as_str().unwrap_or(""),
        );
        shown.cut = v["choices"][0]["finish_reason"] == "length";
    }
    shown.end(out);
    let secs = started.elapsed().as_secs_f64();
    // Failover always replaces the reason with one of these, so the reason alone tells.
    let failed_over = matches!(
        reason.as_str(),
        "local_unavailable" | "tier_unavailable" | "circuit_open"
    );
    let _ = writeln!(
        out,
        "tier={tier} reason={reason} failed_over={failed_over} {secs:.1} s"
    );
    Ok(())
}

/// What has been printed so far: leading blank lines are dropped, a thinking model gets one
/// "(thinking...)" line, and the route line always starts on a line of its own.
#[derive(Default)]
struct Shown {
    text: bool,
    thinking: bool,
    line_open: bool,
    /// The upstream stopped at its output limit (`finish_reason: "length"`), mid-answer.
    cut: bool,
}

impl Shown {
    fn delta(&mut self, out: &mut impl Write, d: &Value) {
        let reasoning = d["reasoning"].as_str().or(d["reasoning_content"].as_str());
        if !self.text && !self.thinking && reasoning.is_some_and(|r| !r.is_empty()) {
            self.thinking = true;
            let _ = writeln!(out, "(thinking...)").and_then(|()| out.flush());
        }
        self.text(out, d["content"].as_str().unwrap_or(""));
    }

    fn text(&mut self, out: &mut impl Write, t: &str) {
        let t = if self.text { t } else { t.trim_start() };
        if t.is_empty() {
            return;
        }
        self.text = true;
        self.line_open = !t.ends_with('\n');
        let _ = write!(out, "{t}").and_then(|()| out.flush());
    }

    fn end(&self, out: &mut impl Write) {
        if !self.text {
            let _ = writeln!(
                out,
                "(no answer text: a thinking model may have spent its whole context thinking)"
            );
        } else if self.line_open {
            let _ = writeln!(out);
        }
        if self.cut {
            let _ = writeln!(
                out,
                "(cut off: the model reached its output limit; raise max_completion_tokens on that tier)"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::url_from_bind;

    #[test]
    fn an_any_address_bind_is_reached_on_loopback() {
        assert_eq!(url_from_bind("0.0.0.0:8090"), "http://127.0.0.1:8090");
        assert_eq!(url_from_bind("[::]:8090"), "http://[::1]:8090");
        assert_eq!(url_from_bind("127.0.0.1:8081"), "http://127.0.0.1:8081");
        assert_eq!(url_from_bind("localhost:8080"), "http://localhost:8080");
    }
}
