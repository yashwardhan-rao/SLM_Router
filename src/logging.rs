//! Append-only JSONL request log. Metadata only: never prompt text, completions or keys. The
//! opt-in prompts file (`log.prompts_path`) uses the same writer and is the one place prompt text
//! is written.

use crate::{
    routing::{Policy, Reason, Target},
    session::SessionSource,
};
use serde::Serialize;
use std::{io::Write, path::PathBuf};

#[derive(Debug, Serialize)]
pub struct Record {
    /// 1; 2 when the line has a `check_score`; 3 with the `Escalated` fields too.
    pub v: u8,
    /// Unix epoch milliseconds.
    pub ts: u64,
    pub request_id: String,
    pub session_id: String,
    pub session_source: SessionSource,
    pub policy: Policy,
    /// `local` or `cloud`: whether the tier that answered runs on this machine.
    pub target: Target,
    /// Name of the tier that answered (`local` / `cloud` for the legacy config).
    pub tier: String,
    pub reason: Reason,
    pub failed_over: bool,
    pub pinned: bool,
    pub stream: bool,
    pub status: u16,
    pub outcome: Outcome,
    pub ttfb_ms: u64,
    pub total_ms: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub tokens_estimated: bool,
    pub saved_usd: Option<f64>,
    /// Rule 5 classifier probability, 3 decimals; null when the classifier is disabled.
    pub classifier_score: Option<f64>,
    /// Version 2 only, which `routing.answer_check = "log"` turns on: the local model's own
    /// probability that its answer is wrong, 3 decimals; null when the answer was not checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_score: Option<Option<f64>>,
    /// Version 3 only, which `answer_check = "escalate"` turns on.
    #[serde(flatten)]
    pub escalated: Option<Escalated>,
}

/// What escalation did. `tier` and the token counts above are always the reply the client got.
#[derive(Debug, Default, Serialize)]
pub struct Escalated {
    /// Null when the answer was not judged weak, or the request could not be escalated.
    pub escalation: Option<Step>,
    /// The tier whose answer was thrown away: the local one when `replaced`, the higher one when
    /// `failed` after it did reply. Null, with the counts, when nothing was thrown away.
    pub discarded_tier: Option<String>,
    pub discarded_prompt_tokens: Option<u64>,
    pub discarded_completion_tokens: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The client got the higher tier's answer.
    Replaced,
    /// The higher tier was tried and the client got the local answer.
    Failed,
}

/// How the request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Ok,
    UpstreamError,
    ClientDisconnect,
    StreamError,
}

pub fn now_ms() -> u64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    d.map_or(0, |d| d.as_millis() as u64)
}

pub struct Logger {
    path: PathBuf,
    /// Owner-only on Unix when it creates the file, which then holds prompt text.
    private: bool,
}

impl Logger {
    pub fn new(path: &str) -> Self {
        let private = false;
        Self {
            path: path.into(),
            private,
        }
    }

    /// A logger for a file of prompt text: owner-only on Unix from the moment it is created.
    pub fn private(path: &str) -> Self {
        let private = true;
        Self {
            path: path.into(),
            private,
        }
    }

    /// A failed write warns on stderr and never fails the request. The file is reopened on every
    /// write so moving it aside (log rotation) is safe.
    // shortcut: a blocking open + write on a tokio worker thread; move it to spawn_blocking if load grows.
    pub fn write<T: Serialize>(&self, rec: &T) {
        let result = serde_json::to_string(rec)
            .map_err(std::io::Error::other)
            .and_then(|line| {
                let mut o = std::fs::OpenOptions::new();
                o.create(true).append(true);
                #[cfg(unix)]
                if self.private {
                    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
                }
                #[cfg(not(unix))]
                let _ = self.private; // Windows: the user's AppData folder is already private.
                let mut f = o.open(&self.path)?;
                // One write call: two writes (`writeln!`) can interleave with another request's line.
                f.write_all(format!("{line}\n").as_bytes())
            });
        if let Err(e) = result {
            eprintln!("slm-router: log write failed: {e}");
        }
    }
}
