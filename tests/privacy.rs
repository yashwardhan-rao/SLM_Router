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

/// Where agents put file contents and shell output: each of these must be seen by the check.
#[tokio::test]
async fn secrets_inside_tool_traffic_stay_off_the_cloud() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let env = "A=1\nDB_PASSWORD=hunter2abc\nPORT=5432";
    // Escaped once more, as `arguments` is: the newlines become the two characters `\n`.
    let args = json!({ "content": env }).to_string();
    let data = json!({ "data": env }).to_string();
    let chat = [
        json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "write", "arguments": args}}]}),
        json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "custom", "custom": {"name": "sh", "input": env}}]}),
        json!({"role": "assistant", "content": null, "function_call": {"name": "write", "arguments": args}}),
        json!({"role": "tool", "tool_call_id": "c1", "content": args}),
        json!({"role": "tool", "tool_call_id": "c1", "content": data}),
    ];
    for m in &chat {
        let mut req = user(HARD);
        req["messages"].as_array_mut().unwrap().insert(0, m.clone());
        assert_eq!(post_chat(&r.base, &req, &[]).await.0, 200, "{m}");
        assert_eq!(r.cloud.count(), 0, "leaked: {m}");
    }
    let items = [
        json!({"type": "function_call", "call_id": "c1", "name": "write", "arguments": args}),
        json!({"type": "function_call", "call_id": "c1", "name": "write", "arguments": data}),
        json!({"type": "custom_tool_call", "call_id": "c1", "name": "sh", "input": env}),
        json!({"type": "custom_tool_call_output", "call_id": "c1", "output": env}),
        json!({"type": "local_shell_call", "call_id": "c1", "action": {"command": ["ls"], "env": {"API_TOKEN": "abc123def456"}}}),
        json!({"type": "shell_call_output", "call_id": "c1", "output": [{"stdout": env}]}),
    ];
    for i in &items {
        let body = json!({"model": "x", "input": [i, {"role": "user", "content": HARD}]});
        let url = format!("{}/v1/responses", r.base);
        let sent = reqwest::Client::new().post(url).json(&body).send().await;
        sent.unwrap();
        assert_eq!(r.cloud.count(), 0, "leaked: {i}");
    }
    assert_eq!(r.local.count(), chat.len() + items.len());
}

#[tokio::test]
async fn ordinary_tool_traffic_and_images_are_not_private() {
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.routing.private_cues = vec!["acme".into()]
    })
    .await;
    let mut req = user(HARD);
    let args =
        json!({"path": "src/main.rs", "text": "let a = 1;\nlet token = next();"}).to_string();
    let image = "data:image/png;base64,iVBORw0KGgo/acme/sk-proj-4fT9xQ2mZ8bL1cV7nR3k";
    let msgs = req["messages"].as_array_mut().unwrap();
    msgs.insert(0, json!({"role": "assistant", "content": null, "tool_calls": [{"id": "call_9aZx2Lq8", "type": "function", "function": {"name": "write", "arguments": args}}]}));
    msgs.insert(
        0,
        json!({"role": "user", "content": [{"type": "image_url", "image_url": {"url": image}}]}),
    );
    post_chat(&r.base, &req, &[]).await;
    assert_eq!(r.cloud.count(), 1);
    // The provider needs a signed link's token to fetch the image, so it is not a leak.
    let link = "https://host.test/x.png?alt=media&token=3f2b9c1e-8d41-4c7a-9e21-aa10bb20cc30";
    let mut req = user(HARD);
    let image =
        json!({"role": "user", "content": [{"type": "image_url", "image_url": {"url": link}}]});
    req["messages"].as_array_mut().unwrap().insert(0, image);
    post_chat(&r.base, &req, &[]).await;
    assert_eq!(r.cloud.count(), 2, "a signed image link");
}
