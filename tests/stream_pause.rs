//! A client that stops reading a stream and comes back must see that the answer was cut off.

mod common;
use axum::{Router, body::Body, routing::post};
use common::*;
use std::{convert::Infallible, time::Duration};

#[tokio::test]
async fn a_reader_paused_past_the_timeout_ends_on_an_error_event() {
    // An endless answer in large chunks, so the socket buffers fill up quickly.
    let line = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{}\"}}}}]}}\n\n",
        "x".repeat(200_000)
    );
    let answer = move || async move {
        let chunks = tokio_stream::iter(std::iter::repeat_with(move || {
            Ok::<_, Infallible>(line.clone())
        }));
        let h = [("content-type", "text/event-stream")];
        (h, Body::from_stream(chunks))
    };
    let up = spawn(Router::new().route("/v1/chat/completions", post(answer))).await;
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        let l = c.local.as_mut().unwrap();
        l.base_url = format!("{up}/v1");
        l.read_timeout_ms = Some(300);
    })
    .await;
    let mut resp = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", r.base))
        .json(&stream_req())
        .send()
        .await
        .unwrap();
    resp.chunk().await.unwrap();
    // The record is written when the router gives up on the client.
    let l = &log_lines_wait(&r.dir.log(), 1).await[0];
    assert_eq!(l["outcome"], "client_disconnect");

    let mut end = Vec::new();
    let read = async {
        while let Some(c) = resp.chunk().await.unwrap() {
            end.extend_from_slice(&c);
            end.drain(..end.len().saturating_sub(1000));
        }
    };
    tokio::time::timeout(Duration::from_secs(20), read)
        .await
        .expect("the stream ends");
    let end = String::from_utf8(end).unwrap();
    let last = end.trim().rsplit("data: ").next().unwrap();
    let err: serde_json::Value = serde_json::from_str(last).unwrap();
    assert_eq!(err["error"]["code"], "stream_interrupted", "{end}");
}
