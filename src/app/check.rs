//! `routing.answer_check = "log"`: after a local tier has answered, ask the same tier whether that
//! answer is right, and log its P(NO) as `check_score`. The client's request and reply never change.

use super::AppState;
use crate::{
    config::TierCfg,
    logging::{Outcome, Record},
    routing::AnswerCheck,
    tokens::estimate,
    upstream::{Api, post_json},
};
use serde_json::{Value, json};
use std::sync::Arc;

/// Longest check prompt, in estimated tokens: the model reads all of it again.
const MAX_TOKENS: usize = 1000;

/// One routed request, as the check sees it. Held until the request is done, checks included, so
/// the count of `AppState::busy` says whether anything else is running.
pub struct Turn {
    question: Option<String>,
    busy: Arc<()>,
}

impl Turn {
    pub fn new(s: &AppState, api: Api, body: &Value, needs_capabilities: bool) -> Self {
        let on = s.cfg.routing.answer_check == AnswerCheck::Log;
        let question = (on && api == Api::Chat && !needs_capabilities)
            .then(|| question(body))
            .flatten();
        let busy = s.busy.clone();
        Self { question, busy }
    }

    /// Writes `rec`, the finished record of a reply from ladder tier `tier`: now, or in the
    /// background once `answer` has been checked, when it is one the check can judge.
    pub fn log(
        self,
        s: &Arc<AppState>,
        rec: Record,
        tier: usize,
        answer: impl FnOnce() -> Option<String>,
    ) {
        let row = Row { s: s.clone(), rec };
        let Some(prompt) = self.prompt(s, &row.rec, tier, answer) else {
            return; // dropping `row` writes it
        };
        tokio::spawn(async move {
            let (mut row, _busy) = (row, self.busy);
            row.rec.check_score = Some(ask(&row.s, tier, &prompt).await);
        });
    }

    fn prompt(
        &self,
        s: &AppState,
        rec: &Record,
        tier: usize,
        answer: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let t = &s.ladder[tier];
        // 2: the state's own handle and this request's. More means another request or check runs.
        let idle = Arc::strong_count(&self.busy) == 2;
        if !(t.local && idle && rec.status == 200 && rec.outcome == Outcome::Ok) {
            return None;
        }
        let question = self.question.as_ref()?;
        let prompt = check_prompt(question, &answer().filter(|a| !a.trim().is_empty())?);
        fits(&prompt, t).then_some(prompt)
    }
}

/// Writes its record when dropped, so a check cut short by a shutdown still leaves the log line.
struct Row {
    s: Arc<AppState>,
    rec: Record,
}

impl Drop for Row {
    fn drop(&mut self) {
        self.s.logger.write(&self.rec);
    }
}

/// The text of a request that is one user message and wants one answer; the check was only ever
/// measured on those.
fn question(body: &Value) -> Option<String> {
    let [m] = body["messages"].as_array()?.as_slice() else {
        return None;
    };
    let text_only = match &m["content"] {
        Value::Array(parts) => parts.iter().all(|p| p["type"] == "text"),
        c => c.is_string(),
    };
    let one = body["n"].is_null() || body["n"] == 1;
    (m["role"] == "user" && text_only && one).then(|| crate::schema::text_of(&m["content"]))
}

/// The answer in a full chat reply, unless it was cut off or is not plain text.
pub fn answer(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let c = &v["choices"][0];
    let text = c["message"]["content"].as_str()?;
    (c["finish_reason"] == "stop").then(|| text.into())
}

// Word for word what the experiment measured; other wording needs measuring again.
fn check_prompt(question: &str, answer: &str) -> String {
    format!(
        "Below are a request and an assistant's answer. Is the answer correct and complete? \
         Reply with one word, YES or NO.\n\n<request>\n{question}\n</request>\n\n\
         <answer>\n{answer}\n</answer>"
    )
}

/// A prompt the tier would truncate gives a meaningless score. 8: the chat template and the reply.
fn fits(prompt: &str, t: &TierCfg) -> bool {
    let n = estimate(prompt);
    n <= MAX_TOKENS && t.max_context_tokens.is_none_or(|max| n + 8 <= max)
}

/// Not through the tier's breaker: a failed check must never take the tier out of routing.
async fn ask(s: &AppState, tier: usize, prompt: &str) -> Option<f64> {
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

    #[test]
    fn only_one_plain_user_message_is_a_question() {
        let q = |messages: Value| question(&json!({"messages": messages}));
        assert_eq!(
            q(json!([{"role": "user", "content": "hi"}])),
            Some("hi".into())
        );
        let parts = json!([{"type": "text", "text": "hi"}]);
        assert_eq!(
            q(json!([{"role": "user", "content": parts}])),
            Some("hi".into())
        );
        let audio = json!([{"type": "text", "text": "hi"}, {"type": "input_audio"}]);
        assert_eq!(q(json!([{"role": "user", "content": audio}])), None);
        assert_eq!(q(json!([{"role": "system", "content": "hi"}])), None);
        let two = json!([{"role": "system", "content": "x"}, {"role": "user", "content": "hi"}]);
        assert_eq!(q(two), None);
        let n2 = json!({"n": 2, "messages": [{"role": "user", "content": "hi"}]});
        assert_eq!(question(&n2), None);
    }
}
