//! `GET /api/requests`: the dashboard's feed of recent log rows.

mod common;
use common::*;

#[tokio::test]
async fn serves_logged_requests_newest_first_with_id_and_model() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    for _ in 0..2 {
        post_chat(&r.base, &user("hi"), &[]).await;
    }
    log_lines_wait(&r.dir.log(), 2).await;
    let rows: Vec<serde_json::Value> = reqwest::get(format!("{}/api/requests?limit=1", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    // Below 1 is clamped up, as SPEC says: 0 is one row, not an empty list.
    let zero: Vec<serde_json::Value> = reqwest::get(format!("{}/api/requests?limit=0", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(zero.len(), 1);
    assert_eq!(rows[0]["id"], rows[0]["request_id"]);
    assert_eq!(rows[0]["model"], "llama-test");
}

#[tokio::test]
async fn a_line_from_before_tiers_takes_its_target_as_the_tier() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    std::fs::write(r.dir.log(), "{\"ts\":1,\"target\":\"cloud\"}\n").unwrap();
    let rows: Vec<serde_json::Value> = reqwest::get(format!("{}/api/requests", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rows[0]["tier"], "cloud");
}

#[tokio::test]
async fn a_bad_limit_is_an_openai_style_400_and_a_set_key_is_required() {
    let r = rig(Mode::Ok, Mode::Ok, |c| c.server.api_key = Some("k".into())).await;
    let url = format!("{}/api/requests", r.base);
    let c = reqwest::Client::new();
    assert_eq!(c.get(&url).send().await.unwrap().status(), 401);
    let bad = c
        .get(format!("{url}?limit=-1"))
        .bearer_auth("k")
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 400);
    let body: serde_json::Value = bad.json().await.unwrap();
    assert_eq!(body["error"]["type"], "invalid_request_error");
    let ok = c.get(&url).bearer_auth("k").send().await.unwrap();
    assert_eq!(ok.status(), 200);
}

#[tokio::test]
async fn a_cloud_row_carries_its_measured_cost_and_a_local_row_none() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    let mut cloud = user("hi");
    cloud["model"] = serde_json::json!("slm-router/cloud");
    post_chat(&r.base, &cloud, &[]).await;
    log_lines_wait(&r.dir.log(), 2).await;
    let rows: Vec<serde_json::Value> = reqwest::get(format!("{}/api/requests", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let (c, l) = (&rows[0], &rows[1]);
    assert_eq!(
        (&c["target"], &l["target"]),
        (&"cloud".into(), &"local".into())
    );
    // The rig prices the cloud at $3 and $15 per million tokens.
    let (p, o) = (
        c["prompt_tokens"].as_f64().unwrap(),
        c["completion_tokens"].as_f64().unwrap(),
    );
    assert!(p + o > 0.0);
    assert!((c["spent_usd"].as_f64().unwrap() - (p * 3.0 + o * 15.0) / 1e6).abs() < 1e-15);
    assert!(l["spent_usd"].is_null());
}

#[tokio::test]
async fn a_failed_cloud_row_has_no_spend() {
    let r = rig(Mode::Ok, Mode::Status(500, "{}"), |_| {}).await;
    let mut cloud = user("hi");
    cloud["model"] = serde_json::json!("slm-router/cloud");
    post_chat(&r.base, &cloud, &[]).await;
    log_lines_wait(&r.dir.log(), 1).await;
    let rows: Vec<serde_json::Value> = reqwest::get(format!("{}/api/requests", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rows[0]["outcome"], "upstream_error");
    assert!(rows[0]["spent_usd"].is_null(), "{}", rows[0]);
}
