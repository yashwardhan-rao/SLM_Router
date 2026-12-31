//! `routing.answer_check = "escalate"`: check a local answer before the client sees it, and re-ask
//! a weak one on the next tier up. Whatever goes wrong here, the client keeps the local answer.

use super::{
    AppState,
    check::{self, Turn},
    defaults::Own,
    guard::Guard,
    target::attempt,
    telemetry::usage,
};
use crate::{
    config::TierCfg,
    logging::Step,
    routing::{AnswerCheck, Features, Policy, Reason, escalation_target},
    tokens::estimate,
    upstream::{Api, Opened, Reply, Unreachable},
};
use axum::http::{HeaderMap, HeaderValue};
use serde_json::Value;

/// The request as it may be sent again, higher up.
pub struct Call<'a> {
    pub body: &'a mut Value,
    pub own: Own,
    pub feats: &'a Features,
    pub policy: Policy,
}

/// What the check did to the reply the client is about to get.
pub struct Checked {
    /// `x-slm-router-answer-check`; None when this request was never a candidate.
    note: Option<&'static str>,
    /// USD spent on the check and on a thrown-away answer, taken off `saved_usd`; None when a
    /// remote tier without prices did the work.
    cost: Option<f64>,
}

impl Checked {
    fn none() -> Self {
        Self {
            note: None,
            cost: Some(0.0),
        }
    }

    pub fn saving(&self, saved: Option<f64>) -> Option<f64> {
        Some(saved? - self.cost?)
    }

    pub fn header(&self, h: &mut HeaderMap) {
        if let Some(note) = self.note {
            h.insert("x-slm-router-answer-check", HeaderValue::from_static(note));
        }
    }

    /// Adds what these tokens cost on `t`; an unpriced local tier costs nothing.
    fn spend(&mut self, t: &TierCfg, prompt: u64, completion: u64) {
        let cost = t.cost(prompt, completion).or(t.local.then_some(0.0));
        self.cost = self.cost.zip(cost).map(|(a, b)| a + b);
    }
}

/// Checks `result`, tier `tier`'s reply, and swaps in a higher tier's when it is weak. Streams,
/// and requests that may not move, are left to the background check, which only logs.
pub async fn run(
    s: &AppState,
    call: Call<'_>,
    turn: &mut Turn,
    rec: &mut Guard,
    result: &mut Result<Opened, Unreachable>,
    tier: &mut usize,
) -> Checked {
    let mut out = Checked::none();
    let on = s.cfg.routing.answer_check == AnswerCheck::Escalate && !rec.stream;
    let Ok(Opened::Full(reply)) = &*result else {
        return out;
    };
    if !(on && reply.status == 200 && turn.has_question()) {
        return out;
    }
    let specs = s.cfg.routing.specs();
    let Some(up) = escalation_target(&specs, *tier, call.feats, call.policy) else {
        return out;
    };
    let question = turn.take_question().unwrap_or_default();
    let (p, c, est) = usage(&reply.body, call.feats.est_prompt_tokens);
    // Set before the waits below, so a client that hangs up is logged with the work done.
    (
        rec.prompt_tokens,
        rec.completion_tokens,
        rec.tokens_estimated,
    ) = (p, c, est);
    out.note = Some("unchecked");
    let answer = || check::answer(&reply.body);
    let Some(prompt) = turn.prompt(s, &question, *tier, answer) else {
        return out;
    };
    let score = check::ask(s, *tier, &prompt).await;
    out.spend(&s.ladder[*tier], estimate(&prompt) as u64, 1);
    rec.check_score = Some(score);
    let Some(score) = score else { return out };
    let limit = s.cfg.routing.answer_check_threshold;
    if !limit.is_some_and(|t| score >= t) {
        out.note = Some("kept");
        return out;
    }
    // Until a better answer is in hand, this is a failed escalation.
    note(rec, Step::Failed, None);
    let (higher, skipped) = attempt(s, call.body, Api::Chat, up, call.own).await;
    match higher {
        Ok(Opened::Full(better)) if !skipped && complete(&better) => {
            out.note = Some("escalated");
            out.spend(&s.ladder[*tier], p, c);
            note(
                rec,
                Step::Replaced,
                Some((s.ladder[*tier].name.clone(), p, c)),
            );
            (rec.target, rec.tier) = (specs[up].target(), s.ladder[up].name.clone());
            // A failover's reason stays: `failed_over` says the two belong together.
            if !rec.failed_over {
                (rec.reason, rec.pinned) = (Reason::AnswerCheck, false);
            }
            (*result, *tier) = (Ok(Opened::Full(better)), up);
        }
        other => {
            out.note = Some("escalation-failed");
            // It replied, but not with a usable answer: those tokens were still spent.
            if let Ok(Opened::Full(r)) = other
                && r.status == 200
            {
                let (p, c, _) = usage(&r.body, call.feats.est_prompt_tokens);
                out.spend(&s.ladder[up], p, c);
                note(rec, Step::Failed, Some((s.ladder[up].name.clone(), p, c)));
            }
        }
    }
    out
}

/// A 200 with text that ended by itself; anything less is no improvement on the local answer.
fn complete(r: &Reply) -> bool {
    r.status == 200 && check::answer(&r.body).is_some_and(|a| !a.trim().is_empty())
}

fn note(rec: &mut Guard, step: Step, discarded: Option<(String, u64, u64)>) {
    let Some(e) = &mut rec.escalated else { return };
    e.escalation = Some(step);
    if let Some((tier, p, c)) = discarded {
        e.discarded_tier = Some(tier);
        (e.discarded_prompt_tokens, e.discarded_completion_tokens) = (Some(p), Some(c));
    }
}
