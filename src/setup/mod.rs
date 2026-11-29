//! `slm-router setup`: pick a local model, measure it on this machine, and write a config that
//! every command then finds. Plain numbered menus on stdin, so it works in any terminal.

/// A line for the user. A failed write to the terminal is not worth failing setup over.
/// Defined before the `mod` lines, so the submodules can use it too.
macro_rules! say {
    ($out:expr, $($t:tt)*) => {{ let _ = writeln!($out, $($t)*); }};
}

mod cloud;
mod key;
mod measure;
mod ollama;
mod pick;
mod prompt;
mod render;

use crate::{
    config::{Config, locate},
    init,
};
use prompt::{EOF, ask, no, yes};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub struct Opts {
    /// The Ollama to use, e.g. `http://127.0.0.1:11434`.
    pub ollama: String,
    /// Where to write the config.
    pub path: PathBuf,
    /// Replace an existing config without asking.
    pub force: bool,
    /// Read the cloud key without echo. Only for a real terminal: scripted input has none.
    pub hide_key: bool,
}

impl Opts {
    /// From the command line and `OLLAMA_HOST`.
    pub fn new(path: Option<String>, force: bool) -> Result<Self, String> {
        let path = match path {
            Some(p) => p.into(),
            None => {
                locate::user_file().ok_or("cannot find your user config folder; pass --path")?
            }
        };
        let ollama = ollama::base_url(std::env::var("OLLAMA_HOST").ok().as_deref());
        Ok(Self {
            ollama,
            path,
            force,
            hide_key: std::io::IsTerminal::is_terminal(&std::io::stdin()),
        })
    }
}

/// Ok(true) when the user wants the router started now; the caller does that with [`start`].
pub async fn run(inp: &mut impl BufRead, out: &mut impl Write, o: &Opts) -> Result<bool, String> {
    let shown = o.path.display();
    // The installers run setup on every upgrade, so an existing config is kept unless asked.
    if o.path.exists() && !o.force {
        say!(out, "You already have a config at {shown}.");
        let a = ask(inp, out, "Keep it? [Y/n] ")?.unwrap_or_default();
        if !no(&a) {
            say!(out, "Kept it. Start the router with:  slm-router start");
            return Ok(false);
        }
    }
    let c = ollama::client();
    pick::wait_for_ollama(inp, out, &c, &o.ollama).await?;
    let (model, m) = loop {
        let model = pick::choose(inp, out, &c, &o.ollama).await?;
        say!(
            out,
            "Measuring {} on this machine; it loads the model once ...",
            model.name
        );
        let m = measure::measure(&c, &o.ollama, &model.name)
            .await
            .map_err(|e| format!("cannot measure {}: {e}", model.name))?;
        say!(out, "{}: {}.", model.name, render::summary(&m));
        if model.can("thinking") {
            say!(
                out,
                "It thinks before it answers. Through the router that stays on, so real answers take \
                       longer than this, and one can spend the whole {}-token context thinking and come back \
                       empty. For quick answers, pick a model without \"thinking\".",
                m.context
            );
        }
        let spills = m.gpu_share > 0.001 && m.gpu_share < 0.999;
        if spills || m.tok_s < 15.0 {
            say!(
                out,
                "That will feel slow: a long answer may take up to {}.",
                render::longest_answer(&m)
            );
            if yes(ask(inp, out, "Pick a different model? [y/N] ")?) {
                continue;
            }
        }
        break (model, m);
    };
    let cloud = cloud::choose(inp, out, o.hide_key).await?;
    let bind = pick::bind_for(out, &o.path).await?;
    let dir = o
        .path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let log = std::path::absolute(dir.join("slm-router.jsonl")).map_err(|e| e.to_string())?;
    let text = render::render(&o.ollama, &model, &m, cloud.as_ref(), &bind, &log);
    Config::from_toml(&text)
        .and_then(|c| c.validate())
        .map_err(|e| format!("setup made a config that does not load, which is a bug: {e}"))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    key::save(out, &o.path, cloud.as_ref())?;
    init::write_text(&o.path, &text, true)?;
    say!(out, "\nWrote {shown}");
    let here = Path::new(locate::FILE_NAME);
    if here.is_file() && std::path::absolute(here).ok() != std::path::absolute(&o.path).ok() {
        say!(
            out,
            "Note: commands run in this folder read ./{} instead.",
            locate::FILE_NAME
        );
    }
    say!(
        out,
        "Any OpenAI client can use it at http://{bind}/v1 with model \"slm-router/auto\"."
    );
    // Only "n" declines: anything else, even the serve command typed here, starts it. Ended input
    // (a script, a pipe) never does, so nothing is left running.
    let a = ask(inp, out, "\nStart the router now? [Y/n] ")?;
    let start = a.is_some_and(|a| !no(&a));
    if !start {
        say!(out, "Start it later with:  slm-router start");
        say!(
            out,
            "Then, in another window:  slm-router ask \"What is the capital of France?\""
        );
    }
    Ok(start)
}

/// Asked once the router is up, so the user sees a real answer come back.
const PROBE: &str = "What is the capital of France?";

/// Start the config setup just wrote in the background and ask it one test question. The window
/// stays free: in the live test, a router holding it looked stuck.
pub async fn start(path: &Path) -> Result<(), String> {
    let cfg = crate::background::start(path).await?;
    println!("\n> slm-router ask \"{PROBE}\"");
    let url = crate::ask::url_from_bind(&cfg.server.bind);
    let key = cfg.server.api_key.as_deref();
    crate::ask::ask(&url, key, PROBE, "auto", None, &mut std::io::stdout()).await?;
    println!(
        "\nIt keeps running in the background, so this window is free. Ask it anything with  \
         slm-router ask \"...\"  and stop it with  slm-router stop"
    );
    Ok(())
}

/// `slm-router` run with no arguments and no config yet, e.g. a double-clicked exe: run setup,
/// then wait for Enter, even after an error, so the window stays open to be read.
pub async fn bare() -> ExitCode {
    let result = match Opts::new(None, false) {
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
