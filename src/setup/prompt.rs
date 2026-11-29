//! The wizard's questions: plain lines on stdin, so they work in any terminal.

use std::io::{BufRead, Write};

pub const EOF: &str = "setup needs answers typed at the keyboard, and its input ended";

/// Print `q` and read one answer, trimmed; None when the input has ended.
pub fn ask(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    q: &str,
) -> Result<Option<String>, String> {
    let _ = write!(out, "{q}").and_then(|()| out.flush());
    let mut line = String::new();
    match inp.read_line(&mut line) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(line.trim().to_string())),
        Err(e) => Err(format!("cannot read the answer: {e}")),
    }
}

pub fn yes(a: Option<String>) -> bool {
    a.is_some_and(|a| a.eq_ignore_ascii_case("y") || a.eq_ignore_ascii_case("yes"))
}

/// Only an explicit no declines a [Y/n] question.
pub fn no(a: &str) -> bool {
    a.eq_ignore_ascii_case("n") || a.eq_ignore_ascii_case("no")
}
