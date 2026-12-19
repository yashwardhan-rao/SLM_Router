//! Token accounting and the counterfactual cloud saving for the request log.

use super::AppState;
use crate::logging::{Outcome, Record, now_ms};
use crate::routing::{Features, Policy, Reason, Target};
use crate::{config::TierCfg, schema::text_of, session::SessionSource};
use axum::http::{HeaderMap, HeaderValue};
use serde_json::{Value, json};

/// (prompt, completion, estimated). Uses the upstream `usage` when present, else a chars/4 estimate.
pub fn usage(body: &[u8], est_prompt: usize) -> (u64, u64, bool) {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let u = &v["usage"];
    // Chat names them prompt/completion, `/v1/responses` names them input/output.
    let p = u["prompt_tokens"].as_u64().or(u["input_tokens"].as_u64());
    let c = u["completion_tokens"]
        .as_u64()
        .or(u["output_tokens"].as_u64());
    match (p, c) {
        (Some(p), Some(c)) => (p, c, false),
        _ => {
            let chars = match v["choices"][0]["message"]["content"].as_str() {
                Some(t) => t.chars().count(),
                None => v["output"].as_array().map_or(0, |items| {
                    items
                        .iter()
                        .map(|i| text_of(&i["content"]).chars().count())
                        .sum()
                }),
            };
            (est_prompt as u64, (chars / 4) as u64, true)
        }
    }
}

/// What the top tier would have cost, minus what `tier` cost. Null when the top tier has no
/// prices, or a remote tier below it has none; an unpriced local tier costs nothing.
pub fn saved_usd(ladder: &[TierCfg], tier: usize, prompt: u64, completion: u64) -> Option<f64> {
    let cost = |t: &TierCfg| match (t.pricing(), t.local) {
        (Some(p), _) => {
            Some((prompt as f64 * p.input_per_mtok + completion as f64 * p.output_per_mtok) / 1e6)
        }
        (None, true) => Some(0.0),
        (None, false) => None,
    };
    let top = ladder.last()?;
    top.pricing()?;
    match tier + 1 == ladder.len() {
        true => Some(0.0),
        false => Some(cost(top)? - cost(&ladder[tier])?),
    }
}

/// `x-slm-router-tier` and `x-slm-router-reason`: the tier that answered and why, as logged;
/// `x-slm-router-request-id`: the log row's `request_id`, for `slm-router label --id`.
pub fn route_headers(h: &mut HeaderMap, rec: &Record) {
    if let Ok(v) = HeaderValue::from_str(&rec.request_id) {
        h.insert("x-slm-router-request-id", v);
    }
    // A tier name that is not a valid header value just goes without its header.
    if let Ok(v) = HeaderValue::from_str(&rec.tier) {
        h.insert("x-slm-router-tier", v);
    }
    let reason = serde_json::to_value(rec.reason).expect("a unit enum");
    if let Some(v) = reason.as_str().and_then(|r| HeaderValue::from_str(r).ok()) {
        h.insert("x-slm-router-reason", v);
    }
}

/// Saves the last user message to `log.prompts_path`, for `slm-router label`. Never for a private
/// request, and never for one too long for `calibrate` to score.
pub fn save_prompt(s: &AppState, rec: &Record, f: &Features) {
    let Some(prompts) = &s.prompts else { return };
    let text = &f.last_user_text;
    let too_long = crate::tokens::estimate(text) + 4 > s.cfg.routing.complex_prompt_tokens;
    if f.private || text.is_empty() || too_long {
        return;
    }
    let (ts, id, tier) = (rec.ts, &rec.request_id, &rec.tier);
    prompts.write(&json!({"ts": ts, "request_id": id, "tier": tier, "prompt": text}));
}

pub fn new_record(seq: u64, session_id: String, source: SessionSource, policy: Policy) -> Record {
    let ts = now_ms();
    Record {
        v: 1,
        ts,
        request_id: format!("{ts:x}-{seq}"),
        session_id,
        session_source: source,
        policy,
        target: Target::Local,
        tier: String::new(),
        reason: Reason::Default,
        failed_over: false,
        pinned: false,
        stream: false,
        status: 0,
        outcome: Outcome::Ok,
        ttfb_ms: 0,
        total_ms: 0,
        prompt_tokens: 0,
        completion_tokens: 0,
        tokens_estimated: false,
        saved_usd: None,
        classifier_score: None,
    }
}

#[cfg(test)]
mod tests {
    use super::usage;

    #[test]
    fn responses_body_usage_is_read() {
        let body = br#"{"object":"response","output":[],"usage":{"input_tokens":27,"output_tokens":10,"total_tokens":37}}"#;
        assert_eq!(usage(body, 99), (27, 10, false));
    }

    #[test]
    fn responses_body_without_usage_estimates_from_output_text() {
        let body = br#"{"object":"response","output":[
            {"type":"reasoning","summary":[]},
            {"type":"message","content":[{"type":"output_text","text":"12345678"}]},
            {"type":"message","content":[{"type":"output_text","text":"1234"}]}]}"#;
        assert_eq!(usage(body, 99), (99, 3, true));
    }

    #[test]
    fn chat_body_still_works() {
        let body = br#"{"choices":[{"message":{"content":"12345678"}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#;
        assert_eq!(usage(body, 99), (5, 2, false));
        assert_eq!(
            usage(br#"{"choices":[{"message":{"content":"12345678"}}]}"#, 99),
            (99, 2, true)
        );
    }
}
