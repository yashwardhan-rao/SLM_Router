//! Fake upstream behaviours added for the v1.0.0 audit fixes; `fake.rs` dispatches to them.
use super::Mode;
use axum::{body::Body, response::IntoResponse, response::Response};
use serde_json::json;
use std::time::Duration;
use tokio_stream::wrappers::ReceiverStream;

type Chunk = Result<String, std::io::Error>;

fn streamed(ctype: &'static str, rx: tokio::sync::mpsc::Receiver<Chunk>) -> Response {
    (
        [("content-type", ctype)],
        Body::from_stream(ReceiverStream::new(rx)),
    )
        .into_response()
}

pub(super) fn respond(mode: &Mode, tag: &'static str) -> Response {
    let (tx, rx) = tokio::sync::mpsc::channel::<Chunk>(4);
    match mode {
        Mode::SlowBody => {
            let usage = json!({"prompt_tokens": 10, "completion_tokens": 5});
            let msg = json!({"role": "assistant", "content": "hello"});
            let out =
                json!({"model": tag, "choices": [{"index": 0, "message": msg}], "usage": usage});
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let _ = tx.send(Ok(out.to_string())).await;
            });
            streamed("application/json", rx)
        }
        Mode::SseDiesMidLine => {
            tokio::spawn(async move {
                let ok = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n";
                let _ = tx.send(Ok(ok.into())).await;
                let _ = tx.send(Ok("data: {\"choices\":[{\"del".into())).await;
                tokio::time::sleep(Duration::from_millis(50)).await;
                let _ = tx
                    .send(Err(std::io::Error::other("upstream crashed")))
                    .await;
            });
            streamed("text/event-stream", rx)
        }
        Mode::RateLimited => {
            let headers = [
                ("retry-after", "7"),
                ("x-ratelimit-remaining-requests", "0"),
                ("x-request-id", "req-123"),
                ("content-type", "text/plain"),
                ("set-cookie", "upstream=secret"),
            ];
            (
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                headers,
                "slow down",
            )
                .into_response()
        }
        _ => unreachable!("fake_more only handles its own modes"),
    }
}
