//! The end of setup: start the new config in the background and ask it one test question.

use super::{Opts, ask, run};
use std::path::Path;
use std::process::ExitCode;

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

/// `slm-router` run with no arguments and no config yet, e.g. a double-clicked exe: run setup,
/// then wait for Enter, even after an error, so the window stays open to be read.
pub async fn bare() -> ExitCode {
    let result = match Opts::new(None, false, None) {
        Ok(o) => match run(&mut std::io::stdin().lock(), &mut std::io::stdout(), &o).await {
            Ok(true) => start(&o.path).await,
            r => r.map(|_| ()),
        },
        Err(e) => Err(e),
    };
    if let Err(e) = &result {
        // A new line first: the error may follow a prompt the input ended on.
        eprintln!("\nslm-router: {e}");
    }
    let _ = ask(
        &mut std::io::stdin().lock(),
        &mut std::io::stdout(),
        "Press Enter to close.",
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(2),
    }
}
