//! The end of setup: start the new config in the background and ask it one test question.

use std::path::Path;

/// Asked once the router is up, so the user sees a real answer come back.
const PROBE: &str = "What is the capital of France?";

/// Start the config setup just wrote in the background and ask it one test question. The window
/// stays free: in the live test, a router holding it looked stuck.
pub async fn start(path: &Path) -> Result<(), String> {
    let cfg = crate::background::start(path).await?;
    let _ = crate::outln!("\n> slm-router ask \"{PROBE}\"");
    let url = crate::ask::url_from_bind(&cfg.server.bind);
    let key = cfg.server.api_key.as_deref();
    crate::ask::ask(&url, key, PROBE, "auto", None, &mut std::io::stdout()).await?;
    let _ = crate::outln!(
        "\nIt keeps running in the background, so this window is free. Ask it anything with  \
         slm-router ask \"...\"  and stop it with  slm-router stop"
    );
    Ok(())
}
