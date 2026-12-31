//! Shared head and tail of both endpoints: parse; then route, call, fail over, pin, relay, log.

use super::{
    AppState,
    check::Turn,
    defaults::Own,
    escalate,
    guard::Guard,
    policy::{effective_policy, route_error, unsupported},
    stream,
    target::{call_up, failed},
    telemetry::{new_record, save_prompt},
};
use crate::{
    errors::ApiError,
    logging::{Escalated, Outcome},
    routing::{
        AnswerCheck, Features, Forced, Policy, Reason, RouteError, classifier_score, decide,
        narrowed,
    },
    session::SessionSource,
    upstream::{Api, Opened},
};
use axum::{
    body::Bytes,
    extract::rejection::BytesRejection,
    http::{HeaderMap, StatusCode},
    response::Response,
};
mod full;

use full::full;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

/// A validated request, ready to route. `body` is forwarded as is, apart from `model`.
pub struct Job {
    pub api: Api,
    pub body: Value,
    pub feats: Features,
    pub sid: String,
    pub source: SessionSource,
    /// The router asked for the stream's usage chunk; the client did not, so it is hidden.
    pub hide_usage: bool,
}

/// The request body as `T`. An over-limit body gets an OpenAI-style 413, not axum's plain text.
pub fn parse_body<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, ApiError> {
    let body =
        body.map_err(|e| ApiError::new(e.status(), "invalid_request_error", e.body_text()))?;
    serde_json::from_slice(&body)
        .map_err(|e| ApiError::bad_request(format!("invalid request body: {e}")))
}

pub async fn serve(s: Arc<AppState>, headers: &HeaderMap, job: Job) -> Result<Response, ApiError> {
    let Job {
        api,
        mut body,
        mut feats,
        sid,
        source,
        hide_usage,
    } = job;
    let policy = effective_policy(s.cfg.server.policy, headers.get("x-router-policy"))?;
    // A tier's own name wins over the `local` / `cloud` aliases.
    let named = body["model"]
        .as_str()
        .and_then(|m| m.strip_prefix("slm-router/"));
    if let Some(n) = named {
        match s.ladder.iter().position(|t| t.name == n) {
            Some(i) => feats.forced = Forced::Tier(i),
            // A typo such as `slm-router/locl` must fail, not quietly route as auto.
            None if !matches!(n, "auto" | "local" | "cloud") => {
                return Err(route_error(RouteError::NoSuchTier));
            }
            None => {}
        }
    }
    // `decide` narrows too; done here as well so the log and pinning see the policy used.
    let policy = narrowed(policy, &feats);
    let started = Instant::now();
    let decision = decide(&feats, &s.cfg.routing, policy, s.pins.get(&sid)).map_err(route_error)?;

    let seq = s.seq.fetch_add(1, Ordering::Relaxed);
    let mut turn = Turn::new(&s, api, &body, feats.needs_capabilities);
    let mut rec = Guard::new(
        s.clone(),
        new_record(seq, sid.clone(), source, policy),
        started,
    );
    // Set before any await, so a client that hangs up is logged against the tier being tried.
    (rec.target, rec.tier) = (decision.target, s.ladder[decision.tier].name.clone());
    rec.reason = decision.reason;
    rec.pinned = decision.reason == Reason::Pinned;
    rec.stream = body["stream"] == true;
    match s.cfg.routing.answer_check {
        AnswerCheck::Off => {}
        AnswerCheck::Log => (rec.v, rec.check_score) = (2, Some(None)),
        AnswerCheck::Escalate => {
            (rec.v, rec.check_score) = (3, Some(None));
            rec.escalated = Some(Escalated::default());
        }
    }
    // shortcut: auto requests score the classifier twice (here and in `decide`, ~30 µs each);
    // carry the score in `Decision` if routing latency ever matters.
    rec.classifier_score =
        classifier_score(&feats, &s.cfg.routing).map(|p| (f64::from(p) * 1000.0).round() / 1000.0);

    // Read before any tier's defaults go into the body.
    let own = Own::of(&body);
    let (mut result, skipped, mut tier) =
        call_up(&s, &mut body, api, &mut rec, decision, &feats, policy).await;
    let local = s.ladder[tier].local;
    if failed(&result, false) && (skipped || local) {
        // A remote tier's own 5xx or 502 is relayed below; a dead local or open circuit is a 503.
        rec.status = 503;
        rec.outcome = Outcome::UpstreamError;
        rec.log();
        let (code, msg) = match local {
            true => (
                "local_unavailable",
                "local model unavailable and no fallback is allowed",
            ),
            false => (
                "circuit_open",
                "upstream circuit open and no fallback is allowed",
            ),
        };
        return Err(ApiError::upstream(StatusCode::SERVICE_UNAVAILABLE, msg).code(code));
    }
    // Checked on the final reply only, so a missing route is never retried elsewhere,
    // and before pinning, so a tier that cannot serve the endpoint is not made sticky.
    if let Ok(Opened::Full(reply)) = &result
        && let Some(err) = unsupported(api, &s.ladder[tier].name, reply)
    {
        (rec.status, rec.ttfb_ms, rec.outcome) = (501, reply.ttfb_ms, Outcome::UpstreamError);
        rec.log();
        return Err(err);
    }
    // May swap in a higher tier's answer, so it comes before pinning and the prompts file.
    let call = escalate::Call {
        body: &mut body,
        own,
        feats: &feats,
        policy,
    };
    let checked = escalate::run(&s, call, &mut turn, &mut rec, &mut result, &mut tier).await;
    // Only auto routing pins. Failovers do not: the cheaper tier is retried (or skipped by its
    // breaker) next turn.
    // An error reply is not a served turn, so it must not make its tier sticky.
    let served = match &result {
        Ok(Opened::Full(reply)) => reply.status < 400,
        Ok(Opened::Stream(_)) => true,
        Err(_) => false,
    };
    let pin = policy == Policy::Auto && !(rec.failed_over || rec.reason == Reason::Forced);
    if served && pin {
        s.pins.set(&sid, tier);
    }
    // Only an answered prompt can be labelled; after failover, so `label` names the tier that answered.
    if served {
        save_prompt(&s, &rec, &feats);
    }
    match result {
        Ok(Opened::Full(reply)) => {
            let est = feats.est_prompt_tokens;
            Ok(full(&s, rec, turn, tier, reply, est, checked))
        }
        // The relay task owns the record and logs it when the stream ends.
        Ok(Opened::Stream(head)) => Ok(stream::relay(
            s,
            rec.into_record(),
            started,
            head,
            tier,
            feats.est_prompt_tokens,
            api,
            hide_usage,
            turn,
        )),
        Err(e) => {
            rec.status = 502;
            rec.outcome = Outcome::UpstreamError;
            rec.log();
            Err(ApiError::upstream(
                StatusCode::BAD_GATEWAY,
                format!("upstream unreachable: {}", e.0),
            ))
        }
    }
}
