mod common;
use common::*;
use serde_json::{Value, json};

async fn default_rig() -> Rig {
    rig(Mode::Ok, Mode::Ok, |_| {}).await
}

#[tokio::test]
async fn models_endpoint_lists_the_three_router_ids() {
    let r = default_rig().await;
    let v: Value = reqwest::get(format!("{}/v1/models", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ids: Vec<_> = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["slm-router/auto", "slm-router/local", "slm-router/cloud"]
    );
}

#[tokio::test]
async fn unknown_routes_and_methods_get_openai_error_bodies() {
    let r = default_rig().await;
    let c = reqwest::Client::new();
    for (req, status, code) in [
        (
            c.get(format!("{}/v1/embeddings", r.base)),
            404,
            "unknown_url",
        ),
        (
            c.get(format!("{}/v1/chat/completions", r.base)),
            405,
            "method_not_allowed",
        ),
    ] {
        let resp = req.send().await.unwrap();
        assert_eq!(resp.status(), status);
        let v: Value = resp.json().await.unwrap();
        assert_eq!(v["error"]["code"], code);
    }
    let v: Value = c
        .get(format!("{}/v1/models", r.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        v["data"][0]["created"].is_i64(),
        "typed SDKs require `created`"
    );
}

#[tokio::test]
async fn simple_request_goes_local_with_model_rewritten_and_response_relayed() {
    let r = default_rig().await;
    let (status, body) = post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!((status, body["model"].as_str()), (200, Some("local")));
    assert_eq!(r.local.last().body["model"], "llama-test");
    assert_eq!(r.cloud.count(), 0);
}

#[tokio::test]
async fn tools_request_goes_to_cloud_with_server_side_key_only() {
    let r = default_rig().await;
    let mut req = user("weather?");
    req["tools"] = json!([{"type": "function", "function": {"name": "w"}}]);
    let (status, _) = post_chat(&r.base, &req, &[("authorization", "Bearer client-secret")]).await;
    assert_eq!(status, 200);
    assert_eq!(r.cloud.last().auth.as_deref(), Some("Bearer sk-cloud"));
    assert_eq!(r.cloud.last().body["model"], "cloud-test");
    assert_eq!(r.local.count(), 0);
}

#[tokio::test]
async fn image_content_parts_route_to_cloud() {
    let r = default_rig().await;
    let part = json!([{"type": "image_url", "image_url": {"url": "http://x/y.png"}}]);
    let mut req = user("see");
    req["messages"][0]["content"] = part;
    post_chat(&r.base, &req, &[]).await;
    assert_eq!((r.cloud.count(), r.local.count()), (1, 0));
}

#[tokio::test]
async fn unknown_fields_pass_through_untouched() {
    let r = default_rig().await;
    let mut req = user("hi");
    req["seed"] = json!(7);
    req["x_custom"] = json!({"a": [1, 2]});
    req["messages"][0]["name"] = json!("bob");
    post_chat(&r.base, &req, &[]).await;
    let seen = r.local.last().body;
    assert_eq!(seen["seed"], 7);
    assert_eq!(seen["x_custom"], json!({"a": [1, 2]}));
    assert_eq!(seen["messages"][0]["name"], "bob");
}

#[tokio::test]
async fn forced_model_and_policy_header_conflict_is_a_400_openai_error() {
    let r = default_rig().await;
    let mut req = user("hi");
    req["model"] = json!("slm-router/cloud");
    let (status, body) = post_chat(&r.base, &req, &[("x-router-policy", "local-only")]).await;
    assert_eq!(status, 400);
    assert!(body["error"]["message"].is_string() && body["error"]["type"].is_string());
    assert_eq!(r.cloud.count() + r.local.count(), 0);
}

#[tokio::test]
async fn malformed_body_is_a_400_openai_error() {
    let r = default_rig().await;
    let (s, body) = post_chat(&r.base, &json!({"nope": 1}), &[]).await;
    assert_eq!(s, 400);
    assert!(body["error"]["message"].is_string());
    assert!(body["error"]["param"].is_null() && body["error"].get("param").is_some());
}

/// The proof of concept from RUSTSEC-2026-0650: each layer hides 120 brackets in a RawValue
/// string, so the parser's depth limit never sees more than one layer at a time.
fn nested_raw_values(layers: usize) -> String {
    let mut nested = "1".to_string();
    for _ in 0..layers {
        let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120))
            .replace('\\', "\\u005c")
            .replace('"', "\\u0022");
        nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
    }
    nested
}

#[tokio::test]
async fn nested_raw_values_are_a_400_and_the_router_stays_up() {
    // Before serde_json 1.0.157 this body overflowed the stack and killed the router.
    let r = default_rig().await;
    let body = nested_raw_values(400);
    let c = reqwest::Client::new();
    for path in ["/v1/chat/completions", "/v1/responses"] {
        let res = c
            .post(format!("{}{path}", r.base))
            .header("content-type", "application/json")
            .body(body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 400, "{path}");
    }
    let models = format!("{}/v1/models", r.base);
    assert_eq!(reqwest::get(&models).await.unwrap().status(), 200);
}

#[tokio::test]
async fn router_bearer_token_is_enforced_when_configured() {
    let r = rig(Mode::Ok, Mode::Ok, |c| c.server.api_key = Some("k".into())).await;
    for path in ["/v1/models", "/health"] {
        let url = format!("{}{path}", r.base);
        assert_eq!(reqwest::get(&url).await.unwrap().status(), 401, "{path}");
    }
    let (s, b) = post_chat(&r.base, &user("hi"), &[("authorization", "Bearer wrong")]).await;
    assert_eq!((s, &b["error"]["code"]), (401, &json!("invalid_api_key")));
    // Same length, prefix of the key, and key with a suffix must all be rejected.
    for bad in ["Bearer j", "Bearer ", "Bearer kk", "k"] {
        let (s, _) = post_chat(&r.base, &user("hi"), &[("authorization", bad)]).await;
        assert_eq!(s, 401, "{bad}");
    }
    let (s, _) = post_chat(&r.base, &user("hi"), &[("authorization", "Bearer k")]).await;
    assert_eq!(s, 200);
    // The scheme is case-insensitive (RFC 7235); the token is not.
    let (s, _) = post_chat(&r.base, &user("hi"), &[("authorization", "bearer k")]).await;
    assert_eq!(s, 200);
}

#[tokio::test]
async fn bad_policy_header_and_context_overflow_are_400s_before_any_upstream_call() {
    let r = default_rig().await;
    let (s, body) = post_chat(&r.base, &user("hi"), &[("x-router-policy", "sometimes")]).await;
    assert_eq!(
        (s, &body["error"]["type"]),
        (400, &json!("invalid_request_error"))
    );
    // Kept local by the header, a prompt over the local context has nowhere to go.
    let long = user(&"word ".repeat(5000));
    let (s, body) = post_chat(&r.base, &long, &[("x-router-policy", "local-only")]).await;
    assert_eq!(
        (s, &body["error"]["code"]),
        (400, &json!("context_length_exceeded"))
    );
    assert_eq!(r.cloud.count() + r.local.count(), 0);
}
