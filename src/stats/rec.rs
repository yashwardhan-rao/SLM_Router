//! One line of the request log, as `stats` and `report` read it.

use serde::Deserialize;

/// The log fields stats reads; extra fields in a line are ignored.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Rec {
    /// Log schema version; absent in hand-written lines, which are read as version 1. Version 2
    /// adds `check_score`, version 3 what escalation did.
    #[serde(default = "one")]
    pub v: u8,
    pub ts: u64,
    pub target: String,
    pub failed_over: bool,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub saved_usd: Option<f64>,
    pub total_ms: u64,
    #[serde(default)]
    pub ttfb_ms: u64,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub status: u16,
    #[serde(default)]
    pub classifier_score: Option<f64>,
    // Defaults keep hand-written or partial lines readable without counting them as errors.
    #[serde(default = "unknown")]
    pub reason: String,
    #[serde(default = "ok")]
    pub outcome: String,
    #[serde(default)]
    pub tokens_estimated: bool,
    /// Absent before v0.6.0, when `target` was the tier.
    #[serde(default)]
    pub tier: Option<String>,
    /// Version 3: `replaced` or `failed`, and the tokens of an answer that was thrown away.
    #[serde(default)]
    pub escalation: Option<String>,
    #[serde(default)]
    pub discarded_tier: Option<String>,
    #[serde(default)]
    pub discarded_prompt_tokens: Option<u64>,
    #[serde(default)]
    pub discarded_completion_tokens: Option<u64>,
}

fn one() -> u8 {
    1
}

fn unknown() -> String {
    "unknown".into()
}

fn ok() -> String {
    "ok".into()
}
