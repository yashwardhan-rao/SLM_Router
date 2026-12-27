//! `slm-router stats` output: printed once, or with `--watch` a full-screen view that keeps itself
//! up to date.

use super::{Summary, live, text};
use crate::logging::now_ms;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

/// `read` summarises the log afresh, so `--since` stays relative to each redraw. `up` says whether
/// the router answers.
pub fn print(
    read: impl Fn() -> Result<Option<Summary>, String>,
    up: impl Fn() -> bool,
    watch: Option<u64>,
    log_path: &str,
) -> Result<(), String> {
    // Names the file, so a typo in `log.path` does not look like a fresh install.
    let render = |s: Option<Summary>| {
        s.map_or_else(
            || format!("no requests logged yet ({log_path} does not exist)"),
            |s| text(&s),
        )
    };
    let Some(secs) = watch else {
        println!("{}", render(read()?));
        return Ok(());
    };
    if secs == 0 {
        return Err("--watch takes a whole number of seconds, at least 1".into());
    }
    if std::io::stdout().is_terminal() {
        // `try_init` can fail half way, and any later error must not leave the screen taken over.
        let done = ratatui::try_init()
            .map_err(|e| format!("cannot take over the terminal: {e}"))
            .and_then(|mut t| screen(&mut t, &read, &up, secs, log_path));
        ratatui::restore();
        return done;
    }
    // Into a file or pipe, frames are appended as plain text.
    loop {
        let frame = format!("{}\n\nevery {secs}s, Ctrl+C to stop\n", render(read()?));
        let mut out = std::io::stdout().lock();
        // A closed stdout (the reader went away) ends the watch instead of looping forever.
        out.write_all(frame.as_bytes())
            .and_then(|()| out.flush())
            .map_err(|e| format!("cannot write the summary: {e}"))?;
        drop(out);
        std::thread::sleep(Duration::from_secs(secs));
    }
}

/// Redraws every `secs` seconds and on a resize, until q, Esc or Ctrl+C.
fn screen(
    terminal: &mut ratatui::DefaultTerminal,
    read: &impl Fn() -> Result<Option<Summary>, String>,
    up: &impl Fn() -> bool,
    secs: u64,
    log_path: &str,
) -> Result<(), String> {
    let io = |e: std::io::Error| format!("cannot draw the view: {e}");
    loop {
        let (summary, up) = (read()?, up());
        let next = Instant::now() + Duration::from_secs(secs);
        loop {
            let frame = live::Frame {
                summary: summary.as_ref(),
                up,
                now_ms: now_ms(),
                log_path,
                every_secs: secs,
            };
            terminal.draw(|f| live::draw(f, &frame)).map_err(io)?;
            if !event::poll(next.saturating_duration_since(Instant::now())).map_err(io)? {
                break;
            }
            // Windows reports a key's release too; raw mode turns Ctrl+C into a plain key.
            if let Event::Key(k) = event::read().map_err(io)?
                && k.kind == KeyEventKind::Press
                && (matches!(k.code, KeyCode::Char('q') | KeyCode::Esc)
                    || k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL))
            {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_seconds_is_an_error() {
        assert!(print(|| Ok(None), || true, Some(0), "x.jsonl").is_err());
    }
}
