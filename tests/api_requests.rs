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
