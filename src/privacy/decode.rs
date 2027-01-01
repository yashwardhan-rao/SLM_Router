//! Text with its escapes undone. Logs and tool output carry JSON inside text, colour codes and
//! URL encoding, whose characters glue themselves to a secret and hide it: in `\nghp_...` the
//! word starts with `n`. A wrong guess only adds a second look: the raw text is checked as well.

/// `None` when there is nothing to undo, which is most text. One forward pass.
pub(super) fn decoded(text: &str) -> Option<String> {
    let marks = ['\\', '%', '\x1b'];
    text.contains(marks).then(|| {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(i) = rest.find(marks) {
            out.push_str(&rest[..i]);
            rest = &rest[i..];
            let (c, used) = escape(rest);
            match c {
                Some(c) => out.push(c),
                None => out.push_str(&rest[..used]),
            }
            rest = &rest[used..];
        }
        out.push_str(rest);
        out
    })
}

/// What the escape at the start of `s` stands for and its length in bytes; no character when it
/// is not an escape, so those bytes stay as they are.
fn escape(s: &str) -> (Option<char>, usize) {
    if let Some(after) = s.strip_prefix('\x1b') {
        return (Some(' '), 1 + ansi(after));
    }
    if let Some(after) = s.strip_prefix('%') {
        let c = hex(after, 2).filter(char::is_ascii_graphic);
        return (c, if c.is_some() { 3 } else { 1 });
    }
    // JSON inside JSON doubles its backslashes, so a whole run of them is one escape.
    let run = s.len() - s.trim_start_matches('\\').len();
    let after = &s[run..];
    let (c, used) = match after.chars().next() {
        Some('n' | 'r') => (Some('\n'), 1),
        Some('t') => (Some(' '), 1),
        Some(c @ ('"' | '\'' | '/')) => (Some(c), 1),
        Some('u') => (hex(&after[1..], 4), 5),
        Some('x') => (hex(&after[1..], 2), 3),
        Some('0') if after.starts_with("033[") => (Some('\x1b'), 3),
        Some('e') if after.starts_with("e[") => (Some('\x1b'), 1),
        _ => (None, 0),
    };
    match c {
        Some('\x1b') => (Some(' '), run + used + ansi(&after[used..])),
        Some(_) => (c, run + used),
        None => (None, run),
    }
}

/// The character whose code is the first `n` hex digits of `s`.
fn hex(s: &str, n: usize) -> Option<char> {
    let digits = s.get(..n)?;
    // `from_str_radix` would take a leading `+`.
    let all_hex = digits.bytes().all(|b| b.is_ascii_hexdigit());
    let code = u32::from_str_radix(digits, 16).ok().filter(|_| all_hex)?;
    char::from_u32(code)
}

/// Length of a terminal colour code after its ESC (`[32m`), 0 when there is none.
fn ansi(s: &str) -> usize {
    let Some(code) = s.strip_prefix('[') else {
        return 0;
    };
    let params = code.bytes().take_while(|b| (0x20..0x40).contains(b));
    let n = params.count();
    let ends = code.as_bytes().get(n).is_some_and(u8::is_ascii_alphabetic);
    if ends { n + 2 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_become_the_text_they_stand_for() {
        for (raw, plain) in [
            (r"a\nb\tc", "a\nb c"),
            (r#"{\"k\":\"v\"}"#, r#"{"k":"v"}"#),
            (r#"{\\\"k\\\":1}"#, r#"{"k":1}"#),
            (r"a\\\\nb", "a\nb"),
            ("\x1b[1;32mok\x1b[0m", " ok "),
            (r"\u001b[32mok \x1b[0m \033[31mred \e[0m", " ok    red  "),
            (r"k\u003dv and k%3Dv", "k=v and k=v"),
            // Not escapes, or cut short: left alone.
            (r"C:\dir 100% %zz %", r"C:\dir 100% %zz %"),
            (r"\u12", r"\u12"),
            (r"\ud83d", r"\ud83d"),
            (r"\é %é", r"\é %é"),
            ("\x1b[32", " [32"),
        ] {
            assert_eq!(decoded(raw).as_deref(), Some(plain), "{raw}");
        }
        assert_eq!(decoded("plain text"), None);
    }

    #[test]
    fn long_runs_of_escapes_stay_linear() {
        let t = std::time::Instant::now();
        for s in ["\\", "\\n", "\\u", "%", "%3", "\x1b[", "\x1b[1;", "\\x1b["] {
            decoded(&s.repeat(1 << 20));
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(60));
    }
}
