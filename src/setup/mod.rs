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
mod render;

use crate::{
    config::{Config, locate},
    init,
};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const EOF: &str = "setup needs answers typed at the keyboard, and its input ended";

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

/// Print `q` and read one answer, trimmed; None when the input has ended.
fn ask(inp: &mut impl BufRead, out: &mut impl Write, q: &str) -> Result<Option<String>, String> {
    let _ = write!(out, "{q}").and_then(|()| out.flush());
    let mut line = String::new();
    match inp.read_line(&mut line) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(line.trim().to_string())),
        Err(e) => Err(format!("cannot read the answer: {e}")),
    }
}

fn yes(a: Option<String>) -> bool {
    a.is_some_and(|a| a.eq_ignore_ascii_case("y") || a.eq_ignore_ascii_case("yes"))
}

/// Ok(true) when the user wants the router started now; the caller does that with [`start`].
pub async fn run(inp: &mut impl BufRead, out: &mut impl Write, o: &Opts) -> Result<bool, String> {
    let shown = o.path.display();
    // The installers run setup on every upgrade, so an existing config is kept unless asked.
    if o.path.exists() && !o.force {
        say!(out, "You already have a config at {shown}.");
        let a = ask(inp, out, "Keep it? [Y/n] ")?.unwrap_or_default();
        if !(a.eq_ignore_ascii_case("n") || a.eq_ignore_ascii_case("no")) {
            say!(
                out,
                "Kept it. Start the router with:  slm-router serve --warmup"
            );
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
    let bind = pick::free_bind()
        .ok_or("ports 8080 to 8099 on 127.0.0.1 are all in use; free one, then run setup again")?;
    if bind != "127.0.0.1:8080" {
        say!(
            out,
            "Port 8080 is taken by another program, so the router will use {bind}."
        );
    }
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
    say!(out, "Start the router:  slm-router serve --warmup");
    say!(
        out,
        "Then ask it:       slm-router ask \"What is the capital of France?\""
    );
    say!(
        out,
        "Or point any OpenAI client at http://{bind}/v1 with model \"slm-router/auto\"."
    );
    // Enter starts it; ended input (a script, a pipe) never does, so nothing is left running.
    let a = ask(inp, out, "\nStart the router now? [Y/n] ")?;
    Ok(a.is_some_and(|a| a.is_empty() || yes(Some(a))))
}

/// Serve the config setup just wrote, warmed up, and ask it one test question.
pub async fn start(path: &Path) -> Result<(), String> {
    crate::serve::run(Config::load(path, None)?, true, true).await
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
