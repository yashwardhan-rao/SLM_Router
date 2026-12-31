//! `GET /api/requests?limit=N`: the newest request-log rows, newest first, for the dashboard.
//! Metadata only, the same lines the log holds, plus `id` and `model` so the UI can label a row.

use super::AppState;
use crate::{config::TierCfg, errors::ApiError};
use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    io::{Read, Seek, SeekFrom},
    sync::Arc,
};

const DEFAULT_LIMIT: usize = 500;
const MAX_LIMIT: usize = 5000;
/// Only this much of the file's end is read, so a log that has grown for months stays cheap.
const TAIL_BYTES: u64 = 4 << 20;

#[derive(Deserialize)]
pub struct Params {
    limit: Option<usize>,
}

pub async fn requests(
    State(s): State<Arc<AppState>>,
    p: Result<Query<Params>, QueryRejection>,
) -> Result<Json<Vec<Value>>, ApiError> {
    // A bad `limit` gets the OpenAI error body, not axum's plain text.
    let Query(p) = p.map_err(|e| ApiError::bad_request(e.body_text()))?;
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let path = s.cfg.log.path.clone();
    let unreadable = |e: String| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            format!("cannot read the request log: {e}"),
        )
    };
    let mut rows = tokio::task::spawn_blocking(move || tail(&path, limit, TAIL_BYTES))
        .await
        .map_err(|e| unreadable(e.to_string()))?
        .map_err(|e| unreadable(e.to_string()))?;
    for r in &mut rows {
        // Lines from before v0.6.0 have no tier: `target` was the tier then, as `stats` reads it.
        if r["tier"].is_null() {
            r["tier"] = r["target"].clone();
        }
        let tier = r["tier"]
            .as_str()
            .and_then(|t| s.ladder.iter().find(|c| c.name == t));
        // Measured spend, priced as `stats` prices it: a cloud row's own tokens at its tier's price.
        let (p, c) = (r["prompt_tokens"].as_u64(), r["completion_tokens"].as_u64());
        let spent = match (tier, p, c) {
            (Some(t), Some(p), Some(c))
                if r["target"] != "local" && r["outcome"] != "upstream_error" =>
            {
                t.cost(p, c)
            }
            _ => None,
        };
        // Plus a higher tier's unused reply to an escalation, which was billed all the same.
        let spent = match (spent, unused_cost(&s.ladder, r)) {
            (a, Some(b)) => Some(a.unwrap_or(0.0) + b),
            (a, None) => a,
        };
        r["id"] = r["request_id"].clone();
        r["model"] = tier.map_or(Value::Null, |t| Value::from(t.model.clone()));
        r["spent_usd"] = spent.map_or(Value::Null, Value::from);
    }
    Ok(Json(rows))
}

fn unused_cost(ladder: &[TierCfg], r: &Value) -> Option<f64> {
    let name = r["discarded_tier"]
        .as_str()
        .filter(|_| r["escalation"] == "failed")?;
    let tier = ladder.iter().find(|t| t.name == name && !t.local)?;
    let p = r["discarded_prompt_tokens"].as_u64()?;
    tier.cost(p, r["discarded_completion_tokens"].as_u64()?)
}

/// The last `limit` parseable lines within the file's last `bytes`, newest first.
/// A missing file is an empty list; any other read error is returned.
fn tail(path: &str, limit: usize, bytes: u64) -> std::io::Result<Vec<Value>> {
    let mut f = match std::fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        f => f?,
    };
    let start = f.metadata()?.len().saturating_sub(bytes);
    // One byte early, so a cut that lands just after a newline keeps the line that follows it.
    f.seek(SeekFrom::Start(start.saturating_sub(1)))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    // A cut in mid-file starts inside a line: drop up to the first newline.
    let text = match (start, text.find('\n')) {
        (0, _) => &text[..],
        (_, Some(i)) => &text[i + 1..],
        (_, None) => "",
    };
    Ok(text
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(Value::is_object)
        .take(limit)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_skipping_junk_and_missing_file_is_empty() {
        let p = std::env::temp_dir().join(format!("slm-api-{}.jsonl", std::process::id()));
        std::fs::write(&p, "{\"ts\":1}\nnot json\n{\"ts\":2}\n{\"ts\":3}\n").unwrap();
        let rows = tail(p.to_str().unwrap(), 2, TAIL_BYTES).unwrap();
        // Cuts at a line boundary (the last 18 bytes are exactly the last two lines) and mid-line (17).
        let ts = |b| {
            tail(p.to_str().unwrap(), 9, b)
                .unwrap()
                .iter()
                .map(|r| r["ts"].as_u64().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!((ts(18), ts(17)), (vec![3, 2], vec![3]));
        std::fs::remove_file(&p).unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| r["ts"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [3, 2]
        );
        assert!(
            tail("no-such-file.jsonl", 5, TAIL_BYTES)
                .unwrap()
                .is_empty()
        );
    }
}
