//! Upstream calls to a tier, each gated by that tier's circuit breaker, and failover up the ladder.

use super::{AppState, guard::Guard};
use crate::{
    routing::{Decision, Features, Policy, Reason, next_up},
    upstream::{Api, Opened, Unreachable, open_stream, post_json},
};
use serde_json::{Value, json};
use std::time::Instant;

/// Calls ladder tier `tier`; one behind an open circuit is skipped (`true`) and reported
/// unreachable. An attempt dropped by a client disconnect is never recorded; the breaker's probe
/// lease covers that.
async fn attempt(
    s: &AppState,
    body: &mut Value,
    api: Api,
    tier: usize,
    own_effort: bool,
) -> (Result<Opened, Unreachable>, bool) {
    let breaker = &s.breakers[tier];
    if !breaker.allow(Instant::now()) {
        return (Err(Unreachable("circuit open".into())), true);
    }
    if !own_effort {
        set_effort(body, api, s.ladder[tier].reasoning_effort.as_deref());
    }
    let result = call(s, body, api, tier).await;
    // A 429 means the tier is alive, so it never counts toward the breaker.
    breaker.record(!failed(&result, false), Instant::now());
    (result, false)
}

/// Calls the decided tier, then moves up the ladder while it fails. Returns the last result,
/// whether that tier's breaker skipped it, and the tier.
pub async fn call_up(
    s: &AppState,
    body: &mut Value,
    api: Api,
    rec: &mut Guard,
    decision: Decision,
    feats: &Features,
    policy: Policy,
) -> (Result<Opened, Unreachable>, bool, usize) {
    let specs = s.cfg.routing.specs();
    let mut tier = decision.tier;
    // A client that sets reasoning itself, in either API's form, keeps it on every tier.
    let own = body.get("reasoning_effort").is_some() || body.get("reasoning").is_some();
    let (mut result, mut skipped) = attempt(s, body, api, tier, own).await;
    // Failover only for routed requests: a forced tier must not leak elsewhere. No byte has
    // reached the client yet, so switching tiers is still invisible to it. Up the ladder only.
    while failed(&result, s.ladder[tier].failover_on_429) && decision.reason != Reason::Forced {
        let Some(next) = next_up(&specs, tier, feats, policy) else {
            break;
        };
        if !rec.failed_over {
            // The first hop's cause: why the tier routing chose did not answer.
            rec.reason = match (skipped, specs[tier].local) {
                (true, _) => Reason::CircuitOpen,
                (false, true) => Reason::LocalUnavailable,
                (false, false) => Reason::TierUnavailable,
            };
            (rec.failed_over, rec.pinned) = (true, false);
        }
        tier = next;
        (rec.target, rec.tier) = (specs[tier].target(), s.ladder[tier].name.clone());
        (result, skipped) = attempt(s, body, api, tier, own).await;
    }
    (result, skipped, tier)
}

/// Sets the tier's `reasoning_effort` in `api`'s form, or removes it for a tier with none, so a
/// failover never carries the previous tier's (say "none") to a model that rejects it.
fn set_effort(body: &mut Value, api: Api, effort: Option<&str>) {
    let (key, value) = match api {
        Api::Chat => ("reasoning_effort", effort.map(Value::from)),
        Api::Responses => ("reasoning", effort.map(|e| json!({ "effort": e }))),
    };
    if let Some(o) = body.as_object_mut() {
        match value {
            Some(v) => o.insert(key.into(), v),
            None => o.remove(key),
        };
    }
}

/// Unreachable or 5xx, or a 429 when `on_429` (the tier's `failover_on_429`). Any other 4xx, or a
/// stream that dies later, means the tier is alive.
pub fn failed(r: &Result<Opened, Unreachable>, on_429: bool) -> bool {
    match r {
        Ok(Opened::Full(reply)) => reply.status >= 500 || (on_429 && reply.status == 429),
        Ok(Opened::Stream(_)) => false,
        Err(_) => true,
    }
}

async fn call(
    s: &AppState,
    body: &mut Value,
    api: Api,
    tier: usize,
) -> Result<Opened, Unreachable> {
    let t = &s.ladder[tier];
    let (key, timeout, http) = (
        t.api_key.as_deref(),
        t.first_byte_timeout(),
        &s.clients[tier],
    );
    body["model"] = Value::from(t.model.as_str());
    if body["stream"] == true {
        open_stream(http, &t.base_url, api, key, body, timeout).await
    } else {
        post_json(http, &t.base_url, api, key, body, timeout)
            .await
            .map(Opened::Full)
    }
}
