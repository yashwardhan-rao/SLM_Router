//! `GET /api/requests?limit=N`: the newest request-log rows, newest first, for the dashboard.
//! Metadata only, the same lines the log holds, plus `id` and `model` so the UI can label a row.

use super::AppState;
use axum::{
    Json,
    extract::{Query, State},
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

pub async fn requests(State(s): State<Arc<AppState>>, Query(p): Query<Params>) -> Json<Vec<Value>> {
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let path = s.cfg.log.path.clone();
    let mut rows = tokio::task::spawn_blocking(move || tail(&path, limit))
        .await
        .unwrap_or_default();
    for r in &mut rows {
        // Lines from before v0.6.0 have no tier: `target` was the tier then, as `stats` reads it.
        if r["tier"].is_null() {
            r["tier"] = r["target"].clone();
        }
        let model = r["tier"]
            .as_str()
            .and_then(|t| s.ladder.iter().find(|c| c.name == t))
            .map(|c| c.model.clone());
        r["id"] = r["request_id"].clone();
        r["model"] = model.map_or(Value::Null, Value::from);
    }
    Json(rows)
}

/// The last `limit` parseable lines, newest first. A missing file is an empty list.
fn tail(path: &str, limit: usize) -> Vec<Value> {
    let read = || -> std::io::Result<String> {
        let mut f = std::fs::File::open(path)?;
        let start = f.metadata()?.len().saturating_sub(TAIL_BYTES);
        f.seek(SeekFrom::Start(start))?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        let text = String::from_utf8_lossy(&buf).into_owned();
        // A cut in mid-file starts inside a line: drop that partial first line.
        Ok(match (start, text.find('\n')) {
            (0, _) => text,
            (_, Some(i)) => text[i + 1..].to_string(),
            (_, None) => String::new(),
        })
    };
    let text = read().unwrap_or_default();
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(Value::is_object)
        .take(limit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_skipping_junk_and_missing_file_is_empty() {
        let p = std::env::temp_dir().join(format!("slm-api-{}.jsonl", std::process::id()));
        std::fs::write(&p, "{\"ts\":1}\nnot json\n{\"ts\":2}\n{\"ts\":3}\n").unwrap();
        let rows = tail(p.to_str().unwrap(), 2);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| r["ts"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [3, 2]
        );
        assert!(tail("no-such-file.jsonl", 5).is_empty());
    }
}
