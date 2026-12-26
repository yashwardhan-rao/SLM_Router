//! A JSON schema's key order is the order a model writes the fields in, so it must reach the
//! upstream as the client sent it.

mod common;
use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn nested_keys_reach_the_upstream_in_the_clients_order() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let schema = r#"{"type":"object","properties":{"reasoning":{"type":"string"},"answer":{"type":"string"}}}"#;
    let mut req = user("hi");
    req["response_format"] = json!({"type": "json_schema",
        "json_schema": serde_json::from_str::<Value>(schema).unwrap()});
    assert_eq!(post_chat(&r.base, &req, &[]).await.0, 200);
    let sent = r.cloud.last().body["response_format"]["json_schema"].to_string();
    assert_eq!(sent, schema);
}
