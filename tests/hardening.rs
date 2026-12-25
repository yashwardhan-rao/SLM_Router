//! Regressions for the v1.0.0 audit: policy conflicts, stream error framing, first-byte scope,
//! relayed headers, stalled upstreams, error replies not pinning, and URL-free 502s.

mod common;
use common::*;
use serde_json::{Value, json};
use slm_router::routing::Policy;
use std::time::{Duration, Instant};

#[tokio::test]
async fn a_header_policy_that_contradicts_the_config_is_a_400_never_an_override() {
    let r = rig(Mode::Ok, Mode::Ok, |c| c.server.policy = Policy::CloudOnly).await;
    let (status, body) =
        post_chat(&r.base, &user("hi"), &[("x-router-policy", "local-only")]).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (400, Some("policy_conflict"))
    );
    assert_eq!(
        r.local.count() + r.cloud.count(),
        0,
        "nothing may be sent anywhere"
    );
    for same in ["cloud-only", "auto"] {
        let (status, _) = post_chat(&r.base, &user("hi"), &[("x-router-policy", same)]).await;
        assert_eq!(status, 200, "{same}");
    }
    assert_eq!(r.local.count(), 0);
}

/// The last SSE event of `text`, parsed: it must be a whole `data:` line on its own.
fn last_event(text: &str) -> Value {
    let last = text
        .split("\n\n")
        .filter(|e| !e.trim().is_empty())
        .last()
        .unwrap();
    let data = last.strip_prefix("data: ").expect("one data line");
    serde_json::from_str(data).unwrap_or_else(|e| panic!("{e}: {last:?}"))
}

#[tokio::test]
async fn an_upstream_dying_mid_line_still_ends_with_a_clean_error_event() {
    let r = rig(Mode::Ok, Mode::SseDiesMidLine, |_| {}).await;
    let mut passthrough = forced_cloud();
    passthrough["stream_options"] = json!({"include_usage": true});
    // Hidden usage (the router filters lines) and plain pass-through take different paths.
    for req in [forced_cloud(), passthrough] {
        let (status, _, text) = fetch(&r.base, &req, &[]).await;
        assert_eq!(status, 200);
        assert_eq!(
            last_event(&text)["error"]["code"],
            "stream_interrupted",
            "{text:?}"
        );
        assert!(
            text.contains("{\"del\n\n"),
            "the half line is closed off: {text:?}"
        );
    }
}

#[tokio::test]
async fn a_slow_body_after_prompt_headers_is_not_a_first_byte_timeout() {
    // first_byte_timeout_ms is 300 in the rig; the body takes 500 ms after the headers.
    let r = rig(Mode::SlowBody, Mode::Ok, |_| {}).await;
    let (status, body) = post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!((status, body["model"].as_str()), (200, Some("local")));
    assert_eq!(r.cloud.count(), 0, "no failover, no second bill");
    assert_eq!(log_lines(&r.dir.log())[0]["failed_over"], false);
}

#[tokio::test]
async fn rate_limit_headers_and_the_body_type_are_relayed_but_not_cookies() {
    let r = rig(Mode::Ok, Mode::RateLimited, |_| {}).await;
    let mut req = user("hi");
    req["model"] = json!("slm-router/cloud");
    let resp = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", r.base))
        .json(&req)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 429);
    let h = resp.headers();
    let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(String::from);
    assert_eq!(get("retry-after").as_deref(), Some("7"));
    assert_eq!(get("x-ratelimit-remaining-requests").as_deref(), Some("0"));
    assert_eq!(get("x-request-id").as_deref(), Some("req-123"));
    assert_eq!(get("content-type").as_deref(), Some("text/plain"));
    assert_eq!(get("set-cookie"), None);
    assert_eq!(resp.text().await.unwrap(), "slow down");
}

#[tokio::test]
async fn a_silent_remote_tier_is_cut_off_by_its_read_timeout() {
    let r = rig(Mode::Ok, Mode::Hang, |c| {
        c.cloud.as_mut().unwrap().read_timeout_ms = Some(300)
    })
    .await;
    let mut req = user("hi");
    req["model"] = json!("slm-router/cloud");
    let started = Instant::now();
    let (status, _) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(status, 502);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn an_error_reply_does_not_pin_the_session() {
    let r = rig(
        Mode::Ok,
        Mode::Status(400, r#"{"error":{"message":"bad"}}"#),
        |_| {},
    )
    .await;
    let sid = [("x-session-id", "s-err")];
    let mut tools = user("hi");
    tools["tools"] = json!([{"type": "function", "function": {"name": "f"}}]);
    let (status, _) = post_chat(&r.base, &tools, &sid).await;
    assert_eq!(status, 400);
    let (status, body) = post_chat(&r.base, &user("hi"), &sid).await;
    assert_eq!((status, body["model"].as_str()), (200, Some("local")));
    assert_eq!(log_lines(&r.dir.log())[1]["pinned"], false);
}

#[tokio::test]
async fn a_502_never_shows_the_upstream_url() {
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.cloud.as_mut().unwrap().base_url = dead_url()
    })
    .await;
    let mut req = user("hi");
    req["model"] = json!("slm-router/cloud");
    let (status, body) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(status, 502);
    let msg = body["error"]["message"].as_str().unwrap();
    assert!(!msg.contains("http") && !msg.contains("127.0.0.1"), "{msg}");
}

#[tokio::test]
async fn an_upstream_redirect_is_relayed_never_followed() {
    let target = fake(Mode::Ok, "target").await;
    let to = format!("{}/chat/completions", target.url);
    let hop = axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(move || async move {
            (
                axum::http::StatusCode::TEMPORARY_REDIRECT,
                [("location", to)],
            )
        }),
    );
    let hop = format!("{}/v1", spawn(hop).await);
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.cloud.as_mut().unwrap().base_url = hop
    })
    .await;
    let mut req = user("hi");
    req["model"] = json!("slm-router/cloud");
    let (status, _) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(
        (status, target.count()),
        (307, 0),
        "the prompt must not follow a redirect"
    );
}

#[tokio::test]
async fn an_unknown_message_role_is_a_400_before_any_tier_is_called() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let mut req = user("hi");
    req["messages"][0]["role"] = json!("wizard");
    let (status, body) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (400, Some("invalid_value"))
    );
    assert_eq!(r.local.count() + r.cloud.count(), 0);
    for role in [
        "system",
        "developer",
        "user",
        "assistant",
        "tool",
        "function",
    ] {
        req["messages"][0]["role"] = json!(role);
        assert_eq!(post_chat(&r.base, &req, &[]).await.0, 200, "{role}");
    }
}
