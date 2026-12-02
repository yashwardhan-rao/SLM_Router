//! `slm-router serve`: warm up if asked, bind, and run until Ctrl+C or SIGTERM.

use crate::{app, config::Config, warmup::warm_up};

const KEEP_OPEN: &str = "The router runs in this window, so leave it open, and use another window to \
     ask it something. Press Ctrl+C here to stop it. To run it without a window, use  slm-router start";

/// Run the router until shutdown.
pub async fn run(cfg: Config, warmup: bool) -> Result<(), String> {
    for w in cfg.warnings() {
        eprintln!("slm-router: warning: {w}");
    }
    if warmup {
        warm_up(&cfg).await;
    }
    let listener = tokio::net::TcpListener::bind(&cfg.server.bind)
        .await
        .map_err(|e| {
            let b = &cfg.server.bind;
            format!(
                "cannot bind {b}: {e}. If another program has that port, pass --bind \
                     with a free one, or run `slm-router setup` again to pick one"
            )
        })?;
    eprintln!("slm-router: listening on http://{}", cfg.server.bind);
    // A person at a terminal must know this window is now the router's; service logs need no such note.
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!("slm-router: {KEEP_OPEN}");
    }
    axum::serve(listener, app::router(cfg))
        .with_graceful_shutdown(shutdown())
        .await
        .map_err(|e| e.to_string())
}

/// A router for this process only, on a free loopback port, for `ask` when none is running.
/// It loads the config as `serve` does, so a missing key or a stale variable shows up here too.
pub async fn in_process(path: &std::path::Path) -> Result<String, String> {
    let cfg = Config::load(path, Some("127.0.0.1:0".into()))?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("cannot open a local port: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        let _ = axum::serve(listener, app::router(cfg)).await;
    });
    Ok(format!("http://{addr}"))
}

/// Ctrl+C, or SIGTERM from systemd / `docker stop`: stop accepting, let open requests finish and log.
async fn shutdown() {
    let ctrl_c = async {
        // A handler that cannot be installed must not read as a signal.
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
    eprintln!("slm-router: shutting down; waiting for open requests");
}
