//! Requests that hold the shared body budget must not take the whole router down with them.

mod common;
use common::*;
use serde_json::json;
use std::time::Duration;
use tokio::{io::AsyncWriteExt, net::TcpStream};

/// A chat request sent by hand: `framing` is its length header, `body` what actually arrives.
async fn raw(base: &str, framing: &str, body: &str) -> TcpStream {
    let mut s = TcpStream::connect(base.strip_prefix("http://").unwrap())
        .await
        .unwrap();
    let head = "POST /v1/chat/completions HTTP/1.1\r\nhost: x\r\ncontent-type: application/json";
    let req = format!("{head}\r\n{framing}\r\n\r\n{body}");
    s.write_all(req.as_bytes()).await.unwrap();
    s
}

#[tokio::test]
async fn routes_without_a_body_answer_while_stalled_uploads_hold_the_budget() {
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.server.max_body_bytes = 4096;
        c.server.max_inflight_body_bytes = 4096;
    })
    .await;
    let _stalled = raw(&r.base, "content-length: 4096", "{").await;
    // The stalled upload really holds the budget: a chat has to wait.
    let hi = user("hi");
    let chat = post_chat(&r.base, &hi, &[]);
    let waited = tokio::time::timeout(Duration::from_millis(500), chat).await;
    assert!(waited.is_err(), "{waited:?}");
    for path in ["/health", "/v1/models", "/api/requests"] {
        let get = reqwest::get(format!("{}{path}", r.base));
        let got = tokio::time::timeout(Duration::from_secs(5), get).await;
        assert_eq!(got.expect(path).unwrap().status(), 200, "{path}");
    }
}

#[tokio::test]
async fn a_small_chunked_request_gives_back_the_room_it_did_not_need() {
    let r = rig(Mode::Ok, Mode::Hang, |c| {
        c.server.max_body_bytes = 4096;
        c.server.max_inflight_body_bytes = 4096;
    })
    .await;
    let mut slow = user("hi");
    slow["model"] = json!("slm-router/cloud");
    let body = slow.to_string();
    let chunks = format!("{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
    let _slow = raw(&r.base, "transfer-encoding: chunked", &chunks).await;
    eventually("the slow request reached the cloud", || {
        r.cloud.count() == 1
    })
    .await;
    let mut quick = user("hi");
    quick["model"] = json!("slm-router/local");
    let chat = post_chat(&r.base, &quick, &[]);
    let got = tokio::time::timeout(Duration::from_secs(5), chat).await;
    assert_eq!(got.expect("the quick chat waited for the slow one").0, 200);
}
