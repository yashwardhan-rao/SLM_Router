//! `slm-router stats` output: printed once, or with `--watch` redrawn in place every few seconds.

use super::{Summary, text};
use std::io::Write;
use std::time::Duration;

/// `read` summarises the log afresh, so `--since` stays relative to each redraw.
pub fn print(
    read: impl Fn() -> Result<Option<Summary>, String>,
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
    use std::io::IsTerminal;
    // Into a file or pipe, frames are appended plainly: escape codes there are just noise.
    let clear = if std::io::stdout().is_terminal() {
        enable_ansi();
        "\x1b[2J\x1b[H"
    } else {
        ""
    };
    loop {
        let body = render(read()?);
        // Clear the screen and go home before each frame, so the summary updates in place.
        let frame = format!("{clear}{body}\n\nevery {secs}s, Ctrl+C to stop\n");
        let mut out = std::io::stdout().lock();
        // A closed stdout (the reader went away) ends the watch instead of looping forever.
        out.write_all(frame.as_bytes())
            .and_then(|()| out.flush())
            .map_err(|e| format!("cannot write the summary: {e}"))?;
        drop(out);
        std::thread::sleep(Duration::from_secs(secs));
    }
}

/// Windows consoles need VT processing switched on to obey the clear-screen sequence.
#[cfg(windows)]
fn enable_ansi() {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: plain console calls on this process's own stdout handle; a failure leaves it as is.
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(h, &mut mode) != 0 {
            SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(windows))]
fn enable_ansi() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_seconds_is_an_error() {
        assert!(print(|| Ok(None), Some(0), "x.jsonl").is_err());
    }
}
