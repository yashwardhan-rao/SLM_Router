mod common;
use common::*;
use serde_json::json;
use std::time::Duration;

/// Router whose local always answers 503; the breaker opens after 2 failures for 1 s, long enough
/// that a slow CI runner still sends the next request inside the cooldown.
async fn dead_local() -> Rig {
    rig(Mode::Status(503, "{}"), Mode::Ok, |c| {
        c.local.as_mut().unwrap().breaker_cooldown_ms = 1000;
    })
    .await
}

#[tokio::test]
async fn third_request_skips_a_dead_local_and_is_logged_as_a_failover() {
    let r = dead_local().await;
    for _ in 0..3 {
        let (status, body) = post_chat(&r.base, &user("hi"), &[]).await;
        assert_eq!((status, body["model"].as_str()), (200, Some("cloud")));
    }
    assert_eq!(r.local.count(), 2, "third request must not reach local");
    let l = &log_lines(&r.dir.log())[2];
    assert_eq!(
        (
            l["reason"].as_str(),
            l["failed_over"].as_bool(),
            l["status"].as_u64()
        ),
        (Some("circuit_open"), Some(true), Some(200))
    );
    let log = std::fs::read(r.dir.log()).unwrap();
    let summary = slm_router::stats::summarize(&log[..], u64::MAX, None);
    assert_eq!(summary.failovers, 3);
}

#[tokio::test]
async fn forced_local_with_an_open_circuit_is_an_immediate_503() {
    let r = dead_local().await;
    post_chat(&r.base, &user("a"), &[]).await;
    post_chat(&r.base, &user("b"), &[]).await;
    let mut req = user("c");
    req["model"] = json!("slm-router/local");
    let (status, body) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "local_unavailable");
    assert_eq!(r.local.count(), 2, "local must not be contacted");
    let (status, _) = post_chat(&r.base, &user("d"), &[("x-router-policy", "local-only")]).await;
    assert_eq!((status, r.local.count()), (503, 2));
}

#[tokio::test]
async fn after_the_cooldown_one_probe_reaches_local() {
    let r = dead_local().await;
    post_chat(&r.base, &user("a"), &[]).await;
    post_chat(&r.base, &user("b"), &[]).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    post_chat(&r.base, &user("probe"), &[]).await;
    assert_eq!(r.local.count(), 3);
    post_chat(&r.base, &user("after a failed probe"), &[]).await;
    assert_eq!(r.local.count(), 3, "the failed probe reopened the breaker");
}

#[tokio::test]
async fn local_4xx_does_not_count_toward_opening() {
    let r = rig(Mode::Status(400, r#"{"error":"bad"}"#), Mode::Ok, |_| {}).await;
    for _ in 0..3 {
        post_chat(&r.base, &user("hi"), &[]).await;
    }
    assert_eq!((r.local.count(), r.cloud.count()), (3, 0));
}

#[tokio::test]
async fn health_reports_an_open_circuit_without_probing() {
    let r = dead_local().await;
    let health = || async {
        let url = format!("{}/health", r.base);
        reqwest::get(url)
            .await
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap()
    };
    let closed = json!({"status": "ok", "tiers": [
        {"name": "local", "circuit": "closed"}, {"name": "cloud", "circuit": "closed"}]});
    assert_eq!(health().await, closed);
    post_chat(&r.base, &user("a"), &[]).await;
    post_chat(&r.base, &user("b"), &[]).await;
    assert_eq!(health().await["tiers"][0]["circuit"], "open");
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(health().await["tiers"][0]["circuit"], "half_open");
    assert_eq!(r.local.count(), 2, "health must not call a tier");
    post_chat(&r.base, &user("probe"), &[]).await;
    assert_eq!(r.local.count(), 3, "health must not take the probe");
}
