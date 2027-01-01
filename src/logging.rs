//! Append-only JSONL request log. Metadata only: never prompt text, completions or keys. The
//! opt-in prompts file (`log.prompts_path`) uses the same writer and is the one place prompt text
//! is written.

use crate::{
    routing::{Policy, Reason, Target},
    session::SessionSource,
};
use serde::Serialize;
use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize)]
pub struct Record {
    /// 1, or 2 when the line has a `check_score`.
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

/// Whether the file ends in half a line, left by a crash or a full disk. Best effort, and only
/// for a regular file: a pipe or `/dev/stdout` cannot be looked at.
fn cut_off(path: &Path) -> bool {
    let last = || -> std::io::Result<u8> {
        let mut f = std::fs::File::open(path)?;
        f.seek(SeekFrom::End(-1))?;
        let mut b = [0];
        f.read_exact(&mut b)?;
        Ok(b[0])
    };
    path.is_file() && last().is_ok_and(|b| b != b'\n')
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
                let start = if cut_off(&self.path) { "\n" } else { "" };
                let mut f = o.open(&self.path)?;
                // One write call: two writes (`writeln!`) can interleave with another request's line.
                f.write_all(format!("{start}{line}\n").as_bytes())
            });
        if let Err(e) = result {
            eprintln!("slm-router: log write failed: {e}");
        }
    }
}
