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

/// Whether to save prompts for `slm-router label`. Default no: it keeps prompt text on disk.
pub fn save_prompts(inp: &mut impl BufRead, out: &mut impl Write) -> Result<bool, String> {
    say!(
        out,
        "\nThe router can save your prompts in a file on this machine. Then, when a local \
         answer falls short,  slm-router label cloud  marks it, and  slm-router calibrate  \
         learns from those marks. Prompts holding a secret are never saved; other personal \
         data, such as card numbers or addresses, can be."
    );
    Ok(yes(ask(inp, out, "Save your prompts? [y/N] ")?))
}
