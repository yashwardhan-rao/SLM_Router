//! Relay an upstream event stream to the client, then write its log record.

use super::{
    AppState,
    check::Turn,
    sse::{SseScan, error_event},
    telemetry::{route_headers, saved_usd},
};
use crate::{
    logging::{Outcome, Record},
    upstream::{Api, StreamHead},
};
use axum::{
    body::{Body, Bytes},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use std::{
    convert::Infallible,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{self, Sender};
use tokio_stream::wrappers::ReceiverStream;

/// Start relaying `head`, the reply of ladder tier `tier`, and return the response immediately.
/// The log record is written when the stream ends, however it ends.
#[allow(clippy::too_many_arguments)] // one call site; a struct would only rename these
pub fn relay(
    s: Arc<AppState>,
    mut rec: Record,
    started: Instant,
    head: StreamHead,
    tier: usize,
    est_prompt: usize,
    api: Api,
    hide_usage: bool,
    turn: Turn,
) -> Response {
    let (status, ctype) = (head.status, head.content_type.clone());
    let mut route = axum::http::HeaderMap::new();
    route_headers(&mut route, &rec);
    (rec.status, rec.ttfb_ms) = (head.status, head.ttfb_ms);
    let (tx, rx) = mpsc::channel::<Result<Bytes, Infallible>>(16);
    // A client that reads nothing for as long as the tier may stay silent is treated as gone.
    let stall = s.ladder[tier].read_timeout();
    tokio::spawn(async move {
        let scan = match hide_usage {
            true => SseScan::hiding_usage(),
            false => SseScan::default(),
        };
        let (outcome, scan) = pump(head, &tx, api, scan, stall).await;
        let (p, c, est) = scan.tokens(est_prompt);
        rec.outcome = outcome;
        (
            rec.prompt_tokens,
            rec.completion_tokens,
            rec.tokens_estimated,
        ) = (p, c, est);
        rec.saved_usd = saved_usd(&s.ladder, tier, p, c);
        rec.total_ms = started.elapsed().as_millis() as u64;
        turn.log(&s, rec, tier, || scan.answer());
        if outcome == Outcome::ClientDisconnect {
            // Returns at once when the client is gone. One that only paused reads what is queued,
            // then this: without it, a cut-off answer would look complete.
            let msg = "the client stopped reading for too long, so the answer was cut off";
            let _ = tx
                .send(Ok(format!("\n\n{}", error_event(api, msg)).into()))
                .await;
        }
    });
    let mut resp = Response::new(Body::from_stream(ReceiverStream::new(rx)));
    *resp.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&ctype) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.extend(route);
    resp
}

/// Forward chunks until the stream ends, the upstream dies or the client goes away (or stops
/// reading for `stall`). Returning drops the upstream response, which cancels the upstream request.
async fn pump(
    head: StreamHead,
    tx: &Sender<Result<Bytes, Infallible>>,
    api: Api,
    mut scan: SseScan,
    stall: Duration,
) -> (Outcome, SseScan) {
    let mut resp = head.resp;
    let mut next = Some(head.first);
    // The last two bytes the client got; nothing sent yet counts as an event boundary.
    let mut last = *b"\n\n";
    loop {
        let chunk = match next.take() {
            Some(first) => Ok(Some(first)),
            None => tokio::select! {
                c = resp.chunk() => c,
                () = tx.closed() => return (Outcome::ClientDisconnect, scan),
            },
        };
        match chunk {
            Ok(Some(b)) => {
                let out = Bytes::from(scan.feed(&b));
                if !out.is_empty() && !forward(tx, out, &mut last, stall).await {
                    return (Outcome::ClientDisconnect, scan);
                }
            }
            Ok(None) => {
                let tail = Bytes::from(scan.tail());
                if !tail.is_empty() && !forward(tx, tail, &mut last, stall).await {
                    return (Outcome::ClientDisconnect, scan);
                }
                return (Outcome::Ok, scan);
            }
            Err(_) => {
                // Counted but not sent: half an event breaks the client's JSON parser before it
                // can read the error.
                scan.tail();
                // Close an open event first, or the error would be glued onto it.
                let mut msg = match last {
                    [b'\n', b'\n'] => Vec::new(),
                    [_, b'\n'] => b"\n".to_vec(),
                    _ => b"\n\n".to_vec(),
                };
                let lost = error_event(api, "upstream connection lost mid-stream");
                msg.extend_from_slice(lost.as_bytes());
                let _ = forward(tx, Bytes::from(msg), &mut last, stall).await;
                return (Outcome::StreamError, scan);
            }
        }
    }
}

/// Send one chunk and remember its last two bytes. False when the client is gone or stalled.
async fn forward(
    tx: &Sender<Result<Bytes, Infallible>>,
    b: Bytes,
    last: &mut [u8; 2],
    stall: Duration,
) -> bool {
    *last = match b.len() {
        0 => *last,
        1 => [last[1], b[0]],
        n => [b[n - 2], b[n - 1]],
    };
    send_within(tx, b, stall).await
}

/// `tx.send` that gives up after `limit`: a client that stops reading must not hold the
/// upstream connection forever.
async fn send_within(tx: &Sender<Result<Bytes, Infallible>>, b: Bytes, limit: Duration) -> bool {
    matches!(
        tokio::time::timeout(limit, tx.send(Ok(b))).await,
        Ok(Ok(()))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_client_that_stops_reading_is_given_up_on() {
        let (tx, _rx) = mpsc::channel(1);
        assert!(send_within(&tx, Bytes::from_static(b"a"), Duration::from_millis(50)).await);
        // The channel is full and nobody reads it: the next send must time out, not hang.
        let started = Instant::now();
        assert!(!send_within(&tx, Bytes::from_static(b"b"), Duration::from_millis(50)).await);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
