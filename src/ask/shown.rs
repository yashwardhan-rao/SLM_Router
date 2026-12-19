//! What `ask` prints of an answer as it streams in.

use serde_json::Value;
use std::io::Write;

/// What has been printed so far: leading blank lines are dropped, a thinking model gets one
/// "(thinking...)" line, and the route line always starts on a line of its own.
#[derive(Default)]
pub struct Shown {
    text: bool,
    thinking: bool,
    line_open: bool,
    /// The upstream stopped at its output limit (`finish_reason: "length"`), mid-answer.
    pub cut: bool,
}

impl Shown {
    pub fn delta(&mut self, out: &mut impl Write, d: &Value) {
        let reasoning = d["reasoning"].as_str().or(d["reasoning_content"].as_str());
        if !self.text && !self.thinking && reasoning.is_some_and(|r| !r.is_empty()) {
            self.thinking = true;
            let _ = writeln!(out, "(thinking...)").and_then(|()| out.flush());
        }
        self.text(out, d["content"].as_str().unwrap_or(""));
    }

    pub fn text(&mut self, out: &mut impl Write, t: &str) {
        let t = if self.text { t } else { t.trim_start() };
        if t.is_empty() {
            return;
        }
        self.text = true;
        self.line_open = !t.ends_with('\n');
        let _ = write!(out, "{t}").and_then(|()| out.flush());
    }

    pub fn end(&self, out: &mut impl Write) {
        if !self.text {
            let _ = writeln!(
                out,
                "(no answer text: a thinking model may have spent its whole context thinking)"
            );
        } else if self.line_open {
            let _ = writeln!(out);
        }
        if self.cut {
            let _ = writeln!(
                out,
                "(cut off: the model reached its output limit; raise max_completion_tokens on that tier)"
            );
        }
    }
}
