//! Choosing the local model: one already in Ollama, or one to download.

use super::{EOF, ask, ollama, ollama::Model};
use std::io::{BufRead, Write};

const INSTALL_OLLAMA: &str = if cfg!(windows) {
    "Install it with  winget install Ollama.Ollama  (or from https://ollama.com/download), then start Ollama."
} else if cfg!(target_os = "macos") {
    "Install it from https://ollama.com/download (or  brew install ollama), then open Ollama."
} else {
    "Install it with  curl -fsSL https://ollama.com/install.sh | sh  then run  ollama serve"
};

/// Ollama runs the local model, so setup waits until it answers, saying how to get it.
pub async fn wait_for_ollama(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    c: &reqwest::Client,
    base: &str,
) -> Result<(), String> {
    loop {
        if let Ok(v) = ollama::version(c, base).await {
            say!(out, "Found Ollama {v} at {base}.");
            return Ok(());
        }
        say!(
            out,
            "Ollama is not answering at {base}. slm-router runs your local model through it."
        );
        say!(out, "{INSTALL_OLLAMA}");
        if ask(inp, out, "Press Enter to try again, or Ctrl+C to quit. ")?.is_none() {
            return Err(format!("Ollama is not answering at {base}"));
        }
    }
}

/// Offered for download. Tags checked against the Ollama library on 2026-11-29; a stale one only
/// makes the pull fail with Ollama's own message, and the menu comes back.
const STARTERS: [(&str, &str); 4] = [
    ("llama3.2:1b", "1.3 GB, runs on almost any machine"),
    ("llama3.2:3b", "2.0 GB, small and quick"),
    (
        "qwen3.5:4b",
        "3.3 GB, tools and images, thinks before it answers",
    ),
    (
        "qwen3.8:27b",
        "17.7 GB, strongest; wants about 20 GB of GPU memory",
    ),
];

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

fn traits(m: &Model) -> String {
    let shown = ["tools", "vision", "thinking"];
    let caps: Vec<&str> = shown.into_iter().filter(|c| m.can(c)).collect();
    format!("{:<6} {}", m.params, caps.join(", "))
}

pub async fn choose(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    c: &reqwest::Client,
    base: &str,
) -> Result<Model, String> {
    loop {
        let models = ollama::models(c, base)
            .await
            .map_err(|e| format!("cannot list Ollama's models: {e}"))?;
        let pick = if models.is_empty() {
            say!(out, "\nOllama has no models yet, so pick one to download.");
            "d".to_string()
        } else {
            say!(
                out,
                "\nWhich model should answer on this machine? Installed in Ollama:"
            );
            for (i, m) in models.iter().enumerate() {
                say!(
                    out,
                    "  {}) {:<22} {:>8}  {}",
                    i + 1,
                    m.name,
                    gb(m.size),
                    traits(m)
                );
            }
            say!(out, "  d) download another model");
            ask(inp, out, "Type a number, or d: ")?.ok_or(EOF)?
        };
        if let Ok(n) = pick.parse::<usize>()
            && (1..=models.len()).contains(&n)
        {
            return Ok(models.into_iter().nth(n - 1).expect("index checked"));
        }
        if !pick.eq_ignore_ascii_case("d") {
            say!(out, "Please type one of the numbers shown, or d.");
            continue;
        }
        let Some(name) = download(inp, out, c, base).await? else {
            continue;
        };
        // Ollama lists a model pulled without a tag under `:latest`.
        let tagged = format!("{name}:latest");
        let models = ollama::models(c, base).await?;
        if let Some(m) = models
            .into_iter()
            .find(|m| m.name == name || m.name == tagged)
        {
            return Ok(m);
        }
    }
}

/// The name of a model it downloaded, or None to go back to the list.
async fn download(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    c: &reqwest::Client,
    base: &str,
) -> Result<Option<String>, String> {
    say!(
        out,
        "\nModels to download (any name from https://ollama.com/library works too):"
    );
    for (i, (name, about)) in STARTERS.iter().enumerate() {
        say!(out, "  {}) {name:<14} {about}", i + 1);
    }
    let a = ask(
        inp,
        out,
        "Type a number or a model name (Enter to go back): ",
    )?
    .ok_or(EOF)?;
    if a.is_empty() {
        return Ok(None);
    }
    let name = match a.parse::<usize>() {
        Ok(n) if (1..=STARTERS.len()).contains(&n) => STARTERS[n - 1].0.to_string(),
        _ => a,
    };
    say!(out, "Downloading {name} ...");
    match ollama::pull(c, base, &name, out).await {
        Ok(()) => Ok(Some(name)),
        Err(e) => {
            say!(out, "Could not download {name}: {e}");
            Ok(None)
        }
    }
}

/// The address to write. The current config's, when it is on loopback and free again (after
/// stopping the router `start` launched from it), so re-running setup keeps the address apps were
/// given. Otherwise the first free port from 8080.
pub async fn bind_for(out: &mut impl Write, config: &std::path::Path) -> Result<String, String> {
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

/// The first free port from 8080, probed with the same loopback bind `serve` makes.
fn free_bind() -> Option<String> {
    let addrs = (8080..=8099).map(|p| format!("127.0.0.1:{p}"));
    addrs
        .into_iter()
        .find(|a| std::net::TcpListener::bind(a).is_ok())
}
