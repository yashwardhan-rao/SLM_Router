//! `slm-router label`: mark a prompt the router saved (`log.prompts_path`) as one the local model
//! answers well enough (`local`) or not (`cloud`), in the labels file `calibrate` reads.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The labels file, beside the config like its `.env`.
pub fn labels_file(config: &Path) -> PathBuf {
    config.with_file_name("slm-router.labels.jsonl")
}

/// Labels the saved prompt with request id `id`, or the newest one, and says what it did. A
/// prompt labelled again keeps only its new label; lines that do not parse are kept as they are.
pub fn label(
    prompts: &Path,
    labels: &Path,
    id: Option<&str>,
    label: &str,
) -> Result<String, String> {
    let saved = read(prompts)?.unwrap_or_default();
    let mut newest_first = saved
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok());
    let row = match id {
        Some(id) => newest_first.find(|r| r["request_id"] == id),
        None => newest_first.next(),
    };
    let row = row.ok_or_else(|| match id {
        Some(id) => format!("no prompt with request id {id} in {}", prompts.display()),
        None => format!("no prompt saved in {} yet", prompts.display()),
    })?;
    let rid = &row["request_id"];
    let prompt = row["prompt"].as_str().filter(|p| !p.is_empty());
    let prompt = prompt.ok_or("that saved row has no prompt text")?;
    // Replaces an earlier label for this request id; a row without one (written by hand) stays.
    let same = |v: &Value| rid.is_string() && v["request_id"] == *rid;
    let old = read(labels)?.unwrap_or_default();
    let was = old
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(same)
        .and_then(|v| v["label"].as_str().map(String::from))
        .filter(|w| w != label)
        .map_or(String::new(), |w| format!(" (was {w})"));
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter(|l| !serde_json::from_str::<Value>(l).is_ok_and(|v| same(&v)))
        .map(String::from)
        .collect();
    lines.push(json!({"prompt": prompt, "label": label, "request_id": rid}).to_string());
    crate::init::write_secret(labels, &(lines.join("\n") + "\n"))?;

    let count = |want: &str| {
        let parsed = lines
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok());
        parsed.filter(|v| v["label"] == want).count()
    };
    let mut short: String = prompt
        .chars()
        .take(60)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if prompt.chars().count() > 60 {
        short.push_str("...");
    }
    let tier = row["tier"].as_str().unwrap_or("?");
    Ok(format!(
        "Labelled {label}{was}: \"{short}\" (request {}, routed to {tier}).\n\
         {} local and {} cloud labels in {}. Tune the classifier on them with: slm-router calibrate",
        rid.as_str().unwrap_or("?"),
        count("local"),
        count("cloud"),
        labels.display()
    ))
}

/// The file's text, or None when it does not exist.
fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}
