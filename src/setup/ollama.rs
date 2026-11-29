//! The Ollama native-API calls `setup` makes to list and pull models.

use serde_json::{Value, json};
use std::io::Write;
use std::time::Duration;

pub struct Model {
    pub name: String,
    pub size: u64,
    /// e.g. "4.2B"; empty when Ollama does not say.
    pub params: String,
    /// e.g. "tools", "vision", "thinking".
    pub caps: Vec<String>,
}

impl Model {
    pub fn can(&self, cap: &str) -> bool {
        self.caps.iter().any(|c| c == cap)
    }
}

/// `OLLAMA_HOST` read the way Ollama reads it: the scheme defaults to http and, without a scheme,
/// the port to 11434. A listen-all address becomes loopback, which a client can connect to.
pub fn base_url(host: Option<&str>) -> String {
    let h = host
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .unwrap_or("127.0.0.1:11434");
    let (scheme, rest) = h.split_once("://").unwrap_or(("http", h));
    let rest = rest.trim_end_matches('/');
    let has_port = rest
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    let rest = match (h.contains("://"), has_port) {
        (false, false) => format!("{rest}:11434"),
        _ => rest.to_string(),
    };
    let rest = match rest
        .strip_prefix("0.0.0.0")
        .or_else(|| rest.strip_prefix("[::]"))
    {
        Some(port) => format!("127.0.0.1{port}"),
        None if rest.starts_with(':') => format!("127.0.0.1{rest}"),
        None => rest,
    };
    format!("{scheme}://{rest}")
}

/// Ollama is local, so like local tiers its calls never go through the user's HTTP proxy.
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .expect("reqwest client builds with its default TLS backend")
}

/// The JSON reply, or Ollama's own `error` message.
pub(super) async fn send(r: reqwest::RequestBuilder) -> Result<Value, String> {
    let resp = r.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    match (status.is_success(), v["error"].as_str()) {
        (true, None) => Ok(v),
        (_, Some(e)) => Err(e.to_string()),
        (false, None) => Err(format!("HTTP {status}")),
    }
}

pub async fn version(c: &reqwest::Client, base: &str) -> Result<String, String> {
    let v = send(c.get(format!("{base}/api/version"))).await?;
    Ok(v["version"].as_str().unwrap_or("?").to_string())
}

/// Installed models that can chat, smallest first.
// shortcut: capabilities come from /api/tags, which lists them on Ollama 0.40; on an Ollama that
// does not, every model shows none (so no tools), add a POST /api/show fallback if that matters.
pub async fn models(c: &reqwest::Client, base: &str) -> Result<Vec<Model>, String> {
    let v = send(c.get(format!("{base}/api/tags"))).await?;
    let strs = |v: &Value| -> Vec<String> {
        let items = v.as_array().into_iter().flatten();
        items.filter_map(|c| c.as_str().map(String::from)).collect()
    };
    let mut models: Vec<Model> = (v["models"].as_array().into_iter().flatten())
        .filter_map(|m| {
            Some(Model {
                name: m["name"].as_str()?.to_string(),
                size: m["size"].as_u64().unwrap_or(0),
                params: m["details"]["parameter_size"].as_str().unwrap_or("").into(),
                caps: strs(&m["capabilities"]),
            })
        })
        // Embedding-only models cannot answer a chat.
        .filter(|m| m.caps.is_empty() || m.can("completion"))
        .collect();
    models.sort_by_key(|m| m.size);
    Ok(models)
}

/// Download `name`, showing progress on one line of `out`. Ollama reports a failure as an
/// `{"error": ...}` line inside a 200 stream, so every line is checked.
pub async fn pull(
    c: &reqwest::Client,
    base: &str,
    name: &str,
    out: &mut impl Write,
) -> Result<(), String> {
    let req = c
        .post(format!("{base}/api/pull"))
        .json(&json!({"model": name}));
    let mut resp = req.send().await.map_err(|e| e.to_string())?;
    let (mut buf, mut last) = (Vec::new(), String::new());
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        buf.extend_from_slice(&chunk);
        while let Some(i) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            if let Some(e) = v["error"].as_str() {
                let _ = writeln!(out);
                return Err(e.to_string());
            }
            let status = v["status"].as_str().unwrap_or("");
            let shown = match (v["completed"].as_u64(), v["total"].as_u64()) {
                (Some(done), Some(total)) if total > 0 => {
                    format!("{status} {}%", done * 100 / total)
                }
                _ => status.to_string(),
            };
            if shown != last {
                let _ = write!(out, "\r  {shown:<60}");
                let _ = out.flush();
                last = shown;
            }
        }
    }
    let _ = writeln!(out);
    match last.as_str() {
        "success" => Ok(()),
        _ => Err("the download stopped before it finished".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::base_url;

    #[test]
    fn ollama_host_is_read_the_way_ollama_reads_it() {
        let cases = [
            (None, "http://127.0.0.1:11434"),
            (Some(""), "http://127.0.0.1:11434"),
            (Some("0.0.0.0"), "http://127.0.0.1:11434"),
            (Some("0.0.0.0:9999"), "http://127.0.0.1:9999"),
            (Some(":11500"), "http://127.0.0.1:11500"),
            (Some("[::]:11434"), "http://127.0.0.1:11434"),
            (Some("gpu-box"), "http://gpu-box:11434"),
            (Some("[::1]"), "http://[::1]:11434"),
            (Some("http://gpu-box:8000/"), "http://gpu-box:8000"),
            (
                Some("https://ollama.example.com"),
                "https://ollama.example.com",
            ),
        ];
        for (host, want) in cases {
            assert_eq!(base_url(host), want, "{host:?}");
        }
    }
}
