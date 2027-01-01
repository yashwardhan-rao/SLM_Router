//! Incremental scan of an OpenAI event stream: reads token usage and hands on whole lines, so a
//! stream that breaks never leaves half an event behind.

use crate::upstream::Api;
use serde_json::{Value, json};

/// Lines longer than this are not SSE we care about; pass them on instead of buffering forever.
const MAX_LINE: usize = 1 << 20;
/// Longer answers are not kept: they are over the answer check's size limit anyway.
const MAX_ANSWER: usize = 16 << 10;

/// The event that ends a stream cut short. Responses-API clients dispatch on the `event:` name,
/// so they get a native `error` event.
pub fn error_event(api: Api, message: &str) -> String {
    let code = "stream_interrupted";
    match api {
        Api::Chat => {
            let e = json!({"error": {"message": message, "type": "upstream_error",
                "param": null, "code": code}});
            format!("data: {e}\n\n")
        }
        Api::Responses => {
            let e = json!({"type": "error", "code": code, "message": message, "param": null});
            format!("event: error\ndata: {e}\n\n")
        }
    }
}

#[derive(Default)]
pub struct SseScan {
    buf: Vec<u8>,
    /// Whole `event:` and `id:` lines, kept back until the data they announce arrives.
    held: Vec<u8>,
    usage: Option<(u64, u64)>,
    out_chars: usize,
    text: String,
    /// The model ended the answer itself (`finish_reason: "stop"`).
    stopped: bool,
    /// Drop the usage-only chunk (and its blank line) from what is forwarded.
    hide_usage: bool,
    skip_blank: bool,
}

impl SseScan {
    /// A scan that also drops the usage-only chunk from what it hands on.
    pub fn hiding_usage() -> Self {
        Self {
            hide_usage: true,
            ..Self::default()
        }
    }

    /// Feed raw upstream bytes, split anywhere; returns the bytes to forward now. A half line,
    /// and the event name before it, wait for the rest.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(end) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=end).collect();
            let hide = self.line(&line) && self.hide_usage;
            if hide {
                self.held.clear();
            } else if !(self.skip_blank && line.trim_ascii().is_empty()) {
                self.held.extend_from_slice(&line);
                if !line.starts_with(b"event:") && !line.starts_with(b"id:") {
                    out.append(&mut self.held);
                }
            }
            self.skip_blank = hide;
        }
        if self.held.len() + self.buf.len() > MAX_LINE {
            // Not an event we parse; the client still gets every byte of it.
            out.append(&mut self.held);
            out.append(&mut self.buf);
        }
        out
    }

    /// What is still kept back when the stream ends: an unterminated last line, or a plain JSON
    /// body. It is scanned too, so a usage chunk without a final newline is counted and hidden.
    pub fn tail(&mut self) -> Vec<u8> {
        let last = std::mem::take(&mut self.buf);
        let mut out = std::mem::take(&mut self.held);
        if self.line(&last) && self.hide_usage {
            return Vec::new();
        }
        out.extend(last);
        out
    }

    /// Scans one line; true when it is a chat usage-only chunk (`choices: []` plus `usage`).
    fn line(&mut self, line: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(line) else {
            return false;
        };
        let Some(data) = text.trim().strip_prefix("data:") else {
            return false;
        };
        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
            return false;
        };
        let u = &v["usage"];
        if let (Some(p), Some(c)) = (u["prompt_tokens"].as_u64(), u["completion_tokens"].as_u64()) {
            self.usage = Some((p, c));
        }
        // `/v1/responses`: terminal events (completed, incomplete, failed) carry `response.usage`;
        // `created` / `in_progress` carry null and are skipped by the `as_u64` checks.
        let r = &v["response"]["usage"];
        if let (Some(p), Some(c)) = (r["input_tokens"].as_u64(), r["output_tokens"].as_u64()) {
            self.usage = Some((p, c));
        }
        let delta = match v["type"] == "response.output_text.delta" {
            true => v["delta"].as_str(),
            false => v["choices"][0]["delta"]["content"].as_str(),
        };
        if let Some(t) = delta {
            self.out_chars += t.chars().count();
            if self.text.len() + t.len() <= MAX_ANSWER {
                self.text.push_str(t);
            }
        }
        self.stopped |= v["choices"][0]["finish_reason"] == "stop";
        v["choices"].as_array().is_some_and(Vec::is_empty) && v["usage"].is_object()
    }

    /// The whole chat answer; None when it was cut off or was too long to keep.
    pub fn answer(self) -> Option<String> {
        let whole = self.text.chars().count() == self.out_chars;
        (self.stopped && whole).then_some(self.text)
    }

    /// (prompt, completion, estimated): the upstream's usage event, else chars / 4.
    pub fn tokens(&self, est_prompt: usize) -> (u64, u64, bool) {
        match self.usage {
            Some((p, c)) => (p, c, false),
            None => (est_prompt as u64, (self.out_chars / 4) as u64, true),
        }
    }
}

#[cfg(test)]
mod tests;
