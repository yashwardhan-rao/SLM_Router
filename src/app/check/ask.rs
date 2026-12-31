//! The check request itself: its prompt, the call to the tier that answered, and the score.

use super::super::AppState;
use crate::{
    config::TierCfg,
    tokens::estimate,
    upstream::{Api, post_json},
};
use serde_json::{Value, json};

/// Longest check prompt, in estimated tokens: the model reads all of it again.
const MAX_TOKENS: usize = 1000;

// Word for word what the experiment measured; other wording needs measuring again.
pub(super) fn prompt(question: &str, answer: &str) -> String {
    format!(
        "Below are a request and an assistant's answer. Is the answer correct and complete? \
         Reply with one word, YES or NO.\n\n<request>\n{question}\n</request>\n\n\
         <answer>\n{answer}\n</answer>"
    )
}

/// A prompt the tier would truncate gives a meaningless score. 8: the chat template and the reply.
pub(super) fn fits(prompt: &str, t: &TierCfg) -> bool {
    let n = estimate(prompt);
    n <= MAX_TOKENS && t.max_context_tokens.is_none_or(|max| n + 8 <= max)
}

/// Not through the tier's breaker: a failed check must never take the tier out of routing.
pub(in crate::app) async fn ask(s: &AppState, tier: usize, prompt: &str) -> Option<f64> {
    let t = &s.ladder[tier];
    let body = json!({
        "model": t.model, "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 1, "temperature": 0, "reasoning_effort": "none",
        "logprobs": true, "top_logprobs": 20,
    });
    let (http, key) = (&s.clients[tier], t.api_key.as_deref());
    let limit = t.first_byte_timeout();
    let reply = post_json(http, &t.base_url, Api::Chat, key, &body, limit)
        .await
        .ok()
        .filter(|r| r.status == 200)?;
    score(&serde_json::from_slice(&reply.body).ok()?)
}

/// P(NO) / (P(YES) + P(NO)) for the reply's first token, 3 decimals; None if it offers neither.
fn score(reply: &Value) -> Option<f64> {
    let top = reply["choices"][0]["logprobs"]["content"][0]["top_logprobs"].as_array()?;
    let p = |word: &str| -> f64 {
        top.iter()
            .filter(|t| {
                t["token"]
                    .as_str()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case(word))
            })
            .filter_map(|t| t["logprob"].as_f64())
            .map(f64::exp)
            .sum()
    };
    let (yes, no) = (p("YES"), p("NO"));
    (yes + no > 0.0).then(|| (no / (yes + no) * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_score_is_the_share_of_no_among_yes_and_no() {
        let reply =
            |top: Value| json!({"choices": [{"logprobs": {"content": [{"top_logprobs": top}]}}]});
        let t = |token: &str, p: f64| json!({"token": token, "logprob": p.ln()});
        let mixed = reply(json!([
            t("YES", 0.5),
            t(" no", 0.2),
            t("No", 0.1),
            t("Maybe", 0.2)
        ]));
        assert_eq!(score(&mixed), Some(0.375));
        assert_eq!(score(&reply(json!([t("YES", 1.0)]))), Some(0.0));
        assert_eq!(score(&reply(json!([t("Maybe", 1.0)]))), None);
        assert_eq!(score(&json!({"error": {"message": "no"}})), None);
    }
}
