//! The address setup writes: the current one, the first free port from 8080, or `--bind`.

use std::io::Write;

/// The address to write. The current config's, when it is on loopback and free again (after
/// stopping the router `start` launched from it), so re-running setup keeps the address apps were
/// given. Otherwise the first free port from 8080.
/// With `--bind`, that address, which must be loopback and free.
pub async fn bind_for(
    out: &mut impl Write,
    config: &std::path::Path,
    given: Option<&str>,
) -> Result<String, String> {
    let text = std::fs::read_to_string(config).ok();
    let old = text.and_then(|t| crate::config::Config::from_toml(&t).ok());
    let old = old.map(|c| c.server.bind);
    if let Some(b) = old.as_deref().filter(|b| crate::ask::reachable(b)) {
        match crate::background::stop(config).await {
            Ok(Some(_)) => say!(
                out,
                "Stopped the running router to apply the new config. Say yes at the end to start \
                 it again, or run  slm-router start  later."
            ),
            _ => say!(
                out,
                "Something is still using {b}, so the new config gets another port."
            ),
        }
    }
    let loopback = |b: &String| {
        b.parse::<std::net::SocketAddr>()
            .is_ok_and(|a| a.ip().is_loopback())
    };
    let free = |b: &String| std::net::TcpListener::bind(b).is_ok();
    if let Some(g) = given {
        check(g)?;
        let g = g.to_string();
        return match free(&g) {
            true => Ok(g),
            false => Err(format!(
                "port {g} is in use by another program; pick another with --bind"
            )),
        };
    }
    if let Some(b) = old.filter(|b| loopback(b) && free(b)) {
        return Ok(b);
    }
    let bind = free_bind()
        .ok_or("ports 8080 to 8099 on 127.0.0.1 are all in use; free one, then run setup again")?;
    if bind != "127.0.0.1:8080" {
        say!(
            out,
            "Port 8080 is taken by another program, so the router will use {bind}."
        );
    }
    Ok(bind)
}

/// `--bind` must be an IP and port on loopback, checked before any question is asked.
pub fn check(g: &str) -> Result<(), String> {
    let addr: std::net::SocketAddr = g.parse().map_err(|_| {
        format!("bad --bind {g:?}: use an IP address and port, such as 127.0.0.1:8090")
    })?;
    // `serve` refuses another address without ROUTER_API_KEY, so setup's own start would fail.
    if !addr.ip().is_loopback() {
        return Err(format!(
            "--bind {g} is not on this machine only; setup writes a loopback address such as \
             127.0.0.1:8090. To serve other machines, edit `bind` afterwards and set ROUTER_API_KEY"
        ));
    }
    Ok(())
}

/// The first free port from 8080, probed with the same loopback bind `serve` makes.
fn free_bind() -> Option<String> {
    let addrs = (8080..=8099).map(|p| format!("127.0.0.1:{p}"));
    addrs
        .into_iter()
        .find(|a| std::net::TcpListener::bind(a).is_ok())
}

#[cfg(test)]
mod tests {
    use super::bind_for;

    #[tokio::test]
    async fn a_given_bind_is_used_only_when_loopback_and_free() {
        let none = std::path::Path::new("no-such-dir/slm-router.toml");
        let mut out = Vec::new();
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let busy = taken.local_addr().unwrap().to_string();
        let e = bind_for(&mut out, none, Some(&busy)).await.unwrap_err();
        assert!(e.contains("in use") && e.contains(&busy), "{e}");
        let e = bind_for(&mut out, none, Some("localhost:8090"))
            .await
            .unwrap_err();
        assert!(e.contains("IP address and port"), "{e}");
        let e = bind_for(&mut out, none, Some("0.0.0.0:8090"))
            .await
            .unwrap_err();
        assert!(e.contains("ROUTER_API_KEY"), "{e}");
        let free = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().to_string()
        };
        assert_eq!(bind_for(&mut out, none, Some(&free)).await.unwrap(), free);
    }
}
