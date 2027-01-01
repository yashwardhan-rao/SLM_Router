//! Secrets that are easy to miss: glued to an escape, holding a `$`, or outside the messages.

mod common;
use common::*;
use serde_json::{Value, json};

const HARD: &str = "Prove that the halting problem is undecidable, step by step.";
const KEY: &str = "ghp_9aZx2Lq8Wm4Rt6Yv0Bn3";

async fn post(r: &Rig, path: &str, body: &Value) {
    let url = format!("{}/v1/{path}", r.base);
    let sent = reqwest::Client::new().post(url).json(body).send().await;
    assert_eq!(sent.unwrap().status(), 200, "{body}");
}

#[tokio::test]
async fn a_secret_behind_an_escape_stays_off_the_cloud() {
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.routing.private_cues = vec!["acme corp".into()]
    })
    .await;
    let texts = [
        format!(r"log: env\n{KEY}"),
        format!("\x1b[32m{KEY}\x1b[0m"),
        format!(r#"Output: {{"o":"a\n{KEY}"}}"#),
        format!("https://x.io/cb?next=a%3D{KEY}"),
        r#"body="{\"password\":\"Qz7Xk2Lm9Pv4\"}""#.into(),
        r"env: A=1\nDB_PASSWORD=hunter2abc\nPORT=1".into(),
        "DB_PASSWORD=Zx8mQ2vT$9k".into(),
        r"log: a\nacme corp".into(),
    ];
    for t in &texts {
        post(&r, "chat/completions", &user(&format!("{HARD} {t}"))).await;
        assert_eq!(r.cloud.count(), 0, "leaked: {t}");
    }
    assert_eq!(r.local.count(), texts.len());
}

#[tokio::test]
async fn a_secret_outside_the_messages_stays_off_the_cloud() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let f = json!({"name": "f", "description": format!("call it with {KEY}"), "parameters": {}});
    let tool = json!([{"type": "function", "function": f}]);
    let chat = [
        ("tools", tool.clone()),
        ("functions", json!([f])),
        ("metadata", json!({"API_TOKEN": "abc123def456"})),
        (
            "response_format",
            json!({"type": "json_schema", "json_schema": {"description": KEY}}),
        ),
    ];
    for (k, v) in chat {
        let mut req = user(HARD);
        req[k] = v;
        post(&r, "chat/completions", &req).await;
        assert_eq!(r.cloud.count(), 0, "leaked: {k}");
    }
    let req = json!({"model": "x", "input": HARD, "tools": tool});
    post(&r, "responses", &req).await;
    assert_eq!(r.cloud.count(), 0, "leaked: responses tools");
    // Only a stateful tier can look up a stored prompt, and no local one here is.
    let prompt = json!({"id": "p", "variables": {"env": KEY}});
    let req = json!({"model": "x", "input": HARD, "prompt": prompt});
    let url = format!("{}/v1/responses", r.base);
    let sent = reqwest::Client::new().post(url).json(&req).send().await;
    let refused = sent.unwrap();
    assert_eq!(refused.status(), 400);
    let body: Value = refused.json().await.unwrap();
    assert_eq!(body["error"]["code"], "stateful_requires_cloud");
    assert_eq!(r.cloud.count(), 0, "leaked: prompt");
}

#[tokio::test]
async fn ordinary_tools_and_an_mcp_login_still_reach_the_cloud() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let schema = json!({"type": "object", "required": ["password"], "properties": {
        "password": {"type": "string", "description": "At least 8 characters, e.g. \\n is fine"},
        "api_key": {"type": "string", "default": "$API_KEY_V2"}}});
    let f = json!({"name": "login", "parameters": schema});
    let mut req = user(HARD);
    req["tools"] = json!([{"type": "function", "function": f}]);
    post(&r, "chat/completions", &req).await;
    assert_eq!(r.cloud.count(), 1, "a schema that names a password");

    // The provider needs this login to call the server, as it needs a signed image link.
    let mcp = json!({"type": "mcp", "server_label": "gh", "server_url": "https://mcp.test/sse",
        "authorization": KEY, "headers": {"Authorization": format!("Bearer {KEY}")}});
    let mut req = json!({"model": "x", "input": HARD, "tools": [mcp]});
    post(&r, "responses", &req).await;
    assert_eq!(r.cloud.count(), 2, "an MCP login");
    req["tools"][0]["server_description"] = json!(KEY);
    post(&r, "responses", &req).await;
    assert_eq!(r.cloud.count(), 2, "only the login is exempt");
}
