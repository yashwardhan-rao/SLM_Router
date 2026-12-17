//! Private content stays on local tiers: the cloud upstream never receives it.

mod common;
use common::*;
use serde_json::json;

const HARD: &str = "Prove that the halting problem is undecidable, step by step.";

#[tokio::test]
async fn a_key_in_any_message_keeps_the_request_off_the_cloud() {
    let mut req = user(HARD);
    let key = json!({"role": "system", "content": "GROQ_API_KEY=gsk_8Hq2LmZ0pX4rT7vB1nC5yW3e"});
    req["messages"].as_array_mut().unwrap().insert(0, key);

    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let (status, _) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(status, 200);
    assert_eq!((r.local.count(), r.cloud.count()), (1, 0));
    let l = &log_lines(&r.dir.log())[0];
    assert_eq!(
        (l["policy"].as_str(), l["target"].as_str()),
        (Some("local-only"), Some("local"))
    );

    // With the local model down it fails instead of leaking to the cloud.
    let r = rig(Mode::Status(503, "{}"), Mode::Ok, |_| {}).await;
    let (status, body) = post_chat(&r.base, &req, &[]).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (503, Some("local_unavailable"))
    );
    assert_eq!(r.cloud.count(), 0);

    // The same prompt without the key goes to the cloud.
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    post_chat(&r.base, &user(HARD), &[]).await;
    assert_eq!(r.cloud.count(), 1);
}

#[tokio::test]
async fn detection_can_be_turned_off_and_private_cues_added() {
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.routing.detect_secrets = false;
        c.routing.private_cues = vec!["acme".into()];
    })
    .await;
    let key = format!("{HARD} sk-proj-4fT9xQ2mZ8bL1cV7nR3k");
    post_chat(&r.base, &user(&key), &[]).await;
    assert_eq!(r.cloud.count(), 1, "with detection off, routing decides");
    post_chat(&r.base, &user(&format!("{HARD} For ACME.")), &[]).await;
    assert_eq!((r.local.count(), r.cloud.count()), (1, 1));
}

#[tokio::test]
async fn a_forced_cloud_model_is_still_sent_to_the_cloud() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let mut req = user("sk-proj-4fT9xQ2mZ8bL1cV7nR3k is this key valid?");
    req["model"] = json!("slm-router/cloud");
    let (status, _) = post_chat(&r.base, &req, &[]).await;
    assert_eq!((status, r.cloud.count()), (200, 1));
}

#[tokio::test]
async fn personal_data_stays_local_only_when_turned_on() {
    let req = user(&format!("{HARD} Then email it to priya@gmail.com."));
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    post_chat(&r.base, &req, &[]).await;
    assert_eq!(r.cloud.count(), 1, "off by default");

    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.routing.detect_personal_data = true
    })
    .await;
    post_chat(&r.base, &req, &[]).await;
    post_chat(
        &r.base,
        &user(&format!("{HARD} Call +44 20 7946 0958.")),
        &[],
    )
    .await;
    assert_eq!((r.local.count(), r.cloud.count()), (2, 0));
    let l = &log_lines(&r.dir.log())[0];
    assert_eq!(l["policy"].as_str(), Some("local-only"));
}
