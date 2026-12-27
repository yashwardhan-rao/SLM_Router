//! A shared budget for request bodies, so a burst of huge prompts cannot exhaust memory.

use super::AppState;
use axum::response::Response;
use axum::{body::HttpBody, extract::Request, extract::State, middleware::Next};
use std::sync::Arc;

/// Budget unit: permits are KiB so the whole budget fits the semaphore's `u32` requests.
const UNIT: usize = 1024;

/// KiB a request reserves: its declared length, or the body limit when it declares none
/// (chunked), never more than the whole budget so a single request can always run.
pub fn kib_for(content_length: Option<usize>, max_body: usize, budget_kib: u32) -> u32 {
    let bytes = content_length.unwrap_or(max_body).min(max_body);
    let kib = bytes.div_ceil(UNIT).max(1);
    u32::try_from(kib).unwrap_or(u32::MAX).min(budget_kib)
}

pub fn budget_kib(bytes: usize) -> u32 {
    u32::try_from(bytes.div_ceil(UNIT))
        .unwrap_or(u32::MAX)
        .max(1)
}

/// Holds the reservation until the response is ready: by then the body has been parsed, sent
/// upstream and dropped (a stream's response is ready once its first chunk arrives).
/// Requests over the budget wait for room rather than fail.
pub async fn reserve(State(s): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    // Exact for a declared length and for no body at all (a GET); unknown when chunked.
    let declared = req.body().size_hint().exact();
    let declared = declared.map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    let n = kib_for(declared, s.cfg.server.max_body_bytes, s.body_budget_kib);
    // The semaphore is never closed, so acquiring only fails if that invariant breaks.
    let _permit = s
        .bodies
        .acquire_many(n)
        .await
        .expect("body budget is never closed");
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservations_round_up_cap_at_the_limits_and_never_hit_zero() {
        assert_eq!(kib_for(Some(0), 1 << 20, 100), 1);
        assert_eq!(kib_for(Some(1025), 1 << 20, 100), 2);
        assert_eq!(
            kib_for(None, 64 * 1024, 1000),
            64,
            "chunked reserves the body limit"
        );
        assert_eq!(
            kib_for(Some(usize::MAX), 64 * 1024, 1000),
            64,
            "a lie is capped at the limit"
        );
        assert_eq!(
            kib_for(None, 1 << 30, 10),
            10,
            "one request always fits the budget"
        );
        assert_eq!(budget_kib(0), 1);
    }
}
