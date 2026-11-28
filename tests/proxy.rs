//! A configured HTTP proxy must never see a local tier's traffic; remote tiers still use it.
//! Its own test binary: it sets process-wide proxy variables.

mod common;
use common::*;
use serde_json::{Value, json};

async fn post(base: &str, body: &Value) -> Value {
    // This client must reach the router directly, not through the proxy under test.
    let c = reqwest::Client::builder().no_proxy().build().unwrap();
    let resp = c.post(format!("{base}/v1/chat/completions")).json(body);
    resp.send().await.unwrap().json().await.unwrap()
}

#[tokio::test]
async fn local_tiers_bypass_the_proxy_and_remote_tiers_use_it() {
    let proxy = fake(Mode::Ok, "proxy").await;
    let root = proxy.url.trim_end_matches("/v1").to_string();
    // SAFETY: the only test in this binary, and it sets these before any client is built.
    unsafe {
        for k in ["NO_PROXY", "no_proxy"] {
            std::env::remove_var(k);
        }
        std::env::set_var("HTTP_PROXY", &root);
        std::env::set_var("http_proxy", &root);
    }
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;

    let body = post(&r.base, &user("hi")).await;
    assert_eq!(body["model"], "local");
    assert_eq!(
        (r.local.count(), proxy.count()),
        (1, 0),
        "a local prompt went via the proxy"
    );

    let mut cloud = user("hi");
    cloud["model"] = json!("slm-router/cloud");
    post(&r.base, &cloud).await;
    assert_eq!(
        (proxy.count(), r.cloud.count()),
        (1, 0),
        "remote tiers keep the proxy"
    );
}
