//! A shared budget for request bodies, so a burst of huge prompts cannot exhaust memory.

use super::AppState;
use crate::errors::ApiError;
use axum::{
    body::{Body, Bytes, HttpBody},
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{sync::Arc, time::Duration};
use tokio_stream::StreamExt;

/// Budget unit: permits are KiB so the whole budget fits the semaphore's `u32` requests.
const UNIT: usize = 1024;
/// Longest silence in the middle of an upload. It holds room others wait for, so a client that
/// stalled or vanished must let go of it.
const UPLOAD_IDLE: Duration = Duration::from_secs(10);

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

/// Reads the body here, so a stalled upload is cut off and a chunked one gives back what it did
/// not use. Holds the rest of the reservation until the response is ready: by then the body has been parsed, sent
/// upstream and dropped (a stream's response is ready once its first chunk arrives).
/// Requests over the budget wait for room rather than fail.
pub async fn reserve(State(s): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    // Exact for a declared length and for no body at all (a GET); unknown when chunked.
    let declared = req.body().size_hint().exact();
    let declared = declared.map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    let max = s.cfg.server.max_body_bytes;
    let n = kib_for(declared, max, s.body_budget_kib);
    // The semaphore is never closed, so acquiring only fails if that invariant breaks.
    let mut permit = s
        .bodies
        .acquire_many(n)
        .await
        .expect("body budget is never closed");
    let (parts, body) = req.into_parts();
    let body = match read(body, max, UPLOAD_IDLE).await {
        Ok(b) => b,
        Err(e) => return e.into_response(),
    };
    let used = kib_for(Some(body.len()), max, s.body_budget_kib);
    drop(permit.split(n.saturating_sub(used) as usize));
    next.run(Request::from_parts(parts, Body::from(body))).await
}

/// The whole body, or as much of it as shows that it is over `max`: the handler's own limit
/// then answers 413.
async fn read(body: Body, max: usize, idle: Duration) -> Result<Bytes, ApiError> {
    let mut chunks = body.into_data_stream();
    let mut buf = Vec::new();
    while buf.len() <= max {
        match tokio::time::timeout(idle, chunks.next()).await {
            Ok(Some(Ok(b))) => buf.extend_from_slice(&b),
            Ok(Some(Err(e))) => {
                let msg = format!("cannot read the request body: {e}");
                return Err(ApiError::bad_request(msg));
            }
            Ok(None) => break,
            Err(_) => {
                let msg = "the request body stopped arriving";
                let status = StatusCode::REQUEST_TIMEOUT;
                return Err(ApiError::new(status, "invalid_request_error", msg));
            }
        }
    }
    Ok(buf.into())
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

    #[tokio::test]
    async fn an_upload_that_stalls_is_cut_off_and_an_oversized_one_is_not_read_to_its_end() {
        let chunk = |s: &'static str| Ok::<_, std::io::Error>(Bytes::from(s));
        let idle = Duration::from_millis(50);
        let whole = Body::from_stream(tokio_stream::iter([chunk("ab"), chunk("cd")]));
        assert_eq!(read(whole, 4, idle).await.unwrap(), "abcd");
        let silent = tokio_stream::iter([chunk("ab")]).chain(tokio_stream::pending());
        let e = read(Body::from_stream(silent), 4, idle).await.unwrap_err();
        assert_eq!(e.into_response().status(), StatusCode::REQUEST_TIMEOUT);
        let endless = Body::from_stream(tokio_stream::iter(std::iter::repeat_with(move || {
            chunk("abc")
        })));
        assert_eq!(read(endless, 4, idle).await.unwrap(), "abcabc");
    }
}
