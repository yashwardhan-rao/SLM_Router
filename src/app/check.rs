//! The answer check (`routing.answer_check`): after a local tier has answered, ask the same tier
//! whether that answer is right, and log its P(NO) as `check_score`. Here it runs after the client
//! has its reply and changes nothing; `escalate` runs it first, for the requests it may move.

mod ask;

pub(super) use ask::ask;

use super::AppState;
use crate::{
    logging::{Outcome, Record},
    routing::AnswerCheck,
    upstream::Api,
};
use serde_json::Value;
use std::sync::Arc;

/// One routed request, as the check sees it. Held until the request is done, checks included, so
/// the count of `AppState::busy` says whether anything else is running.
pub struct Turn {
    question: Option<String>,
    busy: Arc<()>,
}

impl Turn {
    pub fn new(s: &AppState, api: Api, body: &Value, needs_capabilities: bool) -> Self {
        let on = s.cfg.routing.answer_check != AnswerCheck::Off;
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
        let ok = rec.status == 200 && rec.outcome == Outcome::Ok;
        let row = Row { s: s.clone(), rec };
        let question = self.question.as_deref().filter(|_| ok);
        let Some(prompt) = question.and_then(|q| self.prompt(s, q, tier, answer)) else {
            return; // dropping `row` writes it
        };
        tokio::spawn(async move {
            let (mut row, _busy) = (row, self.busy);
            row.rec.check_score = Some(ask(&row.s, tier, &prompt).await);
        });
    }

    /// Takes the question, so that whoever checks it now is the only one that does.
    pub(super) fn take_question(&mut self) -> Option<String> {
        self.question.take()
    }

    pub(super) fn has_question(&self) -> bool {
        self.question.is_some()
    }

    /// The check request for tier `tier`'s answer to `question`, when the check can judge it now.
    pub(super) fn prompt(
        &self,
        s: &AppState,
        question: &str,
        tier: usize,
        answer: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        let t = &s.ladder[tier];
        // 2: the state's own handle and this request's. More means another request or check runs.
        let idle = Arc::strong_count(&self.busy) == 2;
        if !(t.local && idle) {
            return None;
        }
        let prompt = ask::prompt(question, &answer().filter(|a| !a.trim().is_empty())?);
        ask::fits(&prompt, t).then_some(prompt)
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
