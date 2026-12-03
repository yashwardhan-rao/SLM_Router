//! A tier's `reasoning_effort`: sent when the client sets none, in each API's form, and never
//! carried to the next tier on failover.

mod common;
use common::*;
use serde_json::{Value, json};
use slm_router::config::Config;

fn small_thinks_none(c: &mut Config) {
    c.tier[0].reasoning_effort = Some("none".into());
}

async fn post_responses(base: &str, body: &Value) {
    reqwest::Client::new()
        .post(format!("{base}/v1/responses"))
        .json(body)
        .send()
        .await
        .unwrap();
}

#[tokio::test]
async fn the_tier_effort_is_sent_unless_the_client_sets_its_own() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], small_thinks_none).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!(r.t[0].last().body["reasoning_effort"], "none");

    let mut own = user("hi");
    own["reasoning_effort"] = json!("high");
    post_chat(&r.base, &own, &[]).await;
    assert_eq!(r.t[0].last().body["reasoning_effort"], "high");

    // The OpenRouter-style object counts as the client's own setting too.
    let mut obj = user("hi");
    obj["reasoning"] = json!({"effort": "low"});
    post_chat(&r.base, &obj, &[]).await;
    let seen = r.t[0].last().body;
    assert_eq!(
        (seen.get("reasoning_effort"), &seen["reasoning"]),
        (None, &json!({"effort": "low"}))
    );
}

#[tokio::test]
async fn a_tier_without_an_effort_sends_none_of_its_own() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], |_| {}).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!(r.t[0].last().body.get("reasoning_effort"), None);
}

#[tokio::test]
async fn failover_does_not_carry_the_previous_tiers_effort() {
    let r = rig3(
        [Mode::Status(503, "{}"), Mode::Ok, Mode::Ok],
        small_thinks_none,
    )
    .await;
    let (status, body) = post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!((status, body["model"].as_str()), (200, Some("mid")));
    assert_eq!(r.t[0].last().body["reasoning_effort"], "none");
    assert_eq!(r.t[1].last().body.get("reasoning_effort"), None);
}

#[tokio::test]
async fn failover_sends_the_next_tiers_own_effort() {
    let r = rig3([Mode::Status(503, "{}"), Mode::Ok, Mode::Ok], |c| {
        small_thinks_none(c);
        c.tier[1].reasoning_effort = Some("low".into());
    })
    .await;
    post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!(r.t[1].last().body["reasoning_effort"], "low");
}

#[tokio::test]
async fn the_responses_api_gets_it_as_reasoning_effort() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], small_thinks_none).await;
    post_responses(&r.base, &json!({"model": "x", "input": "hi"})).await;
    let seen = r.t[0].last();
    assert_eq!(seen.path, "/v1/responses");
    assert_eq!(seen.body["reasoning"], json!({"effort": "none"}));
    assert_eq!(seen.body.get("reasoning_effort"), None);

    let own = json!({"model": "x", "input": "hi", "reasoning": {"summary": "auto"}});
    post_responses(&r.base, &own).await;
    assert_eq!(r.t[0].last().body["reasoning"], json!({"summary": "auto"}));
}

#[test]
fn an_unknown_effort_is_rejected_at_load() {
    let dir = TempDir::new();
    let toml = ladder_toml(["http://a", "http://b", "http://c"], &dir.log());
    let typo = toml.replace(
        "local = true\n",
        "local = true\nreasoning_effort = \"nnone\"\n",
    );
    let err = Config::from_toml(&typo)
        .and_then(|c| c.validate())
        .unwrap_err();
    assert!(
        err.contains("reasoning_effort \"nnone\" must be one of none,"),
        "{err}"
    );
    let ok = toml.replace(
        "local = true\n",
        "local = true\nreasoning_effort = \"none\"\n",
    );
    Config::from_toml(&ok).and_then(|c| c.validate()).unwrap();
}
