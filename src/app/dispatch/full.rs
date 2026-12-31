//! The tail for a full (non-stream) reply: log it, then relay it.

use super::super::{
    AppState,
    check::{self, Turn},
    escalate::Checked,
    guard::Guard,
    telemetry::{route_headers, saved_usd, usage},
};
use crate::{logging::Outcome, upstream::Reply};
use axum::{
    http::{HeaderValue, StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

/// Status, body and the allowlisted headers as the upstream sent them.
fn relay(mut r: Reply) -> Response {
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::BAD_GATEWAY);
    // Set before `into_response`, which would otherwise label the bytes octet-stream.
    let json = HeaderValue::from_static("application/json");
    r.headers.entry(CONTENT_TYPE).or_insert(json);
    (status, r.headers, r.body).into_response()
}

/// Logs a full (non-stream) reply of tier `tier`, then relays it.
pub(super) fn full(
    s: &Arc<AppState>,
    mut rec: Guard,
    turn: Turn,
    tier: usize,
    mut reply: Reply,
    est_prompt: usize,
    checked: Checked,
) -> Response {
    let ok = reply.status < 400;
    let (p, c, est) = match ok {
        true => usage(&reply.body, est_prompt),
        false => (0, 0, false),
    };
    (rec.status, rec.ttfb_ms) = (reply.status, reply.ttfb_ms);
    rec.outcome = if ok {
        Outcome::Ok
    } else {
        Outcome::UpstreamError
    };
    (
        rec.prompt_tokens,
        rec.completion_tokens,
        rec.tokens_estimated,
    ) = (p, c, est);
    rec.saved_usd = checked.saving(saved_usd(&s.ladder, tier, p, c));
    route_headers(&mut reply.headers, &rec);
    checked.header(&mut reply.headers);
    turn.log(s, rec.finish(), tier, || check::answer(&reply.body));
    relay(reply)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_reply_without_a_content_type_is_relayed_as_json() {
        let r = super::Reply {
            status: 200,
            headers: Default::default(),
            body: "{}".into(),
            ttfb_ms: 0,
        };
        assert_eq!(
            super::relay(r).headers()["content-type"],
            "application/json"
        );
    }
}
