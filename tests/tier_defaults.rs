//! Per-tier request defaults, `reasoning_effort` and `max_completion_tokens`: sent when the client
//! sets none of its own, in each API's form, and never carried to the next tier on failover.

mod common;
use common::*;
use serde_json::{Value, json};
use slm_router::config::Config;

fn small_defaults(c: &mut Config) {
    c.tier[0].reasoning_effort = Some("none".into());
    c.tier[0].max_completion_tokens = Some(16384);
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
async fn the_tier_defaults_are_sent_unless_the_client_sets_its_own() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], small_defaults).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    let seen = r.t[0].last().body;
    assert_eq!(seen["reasoning_effort"], "none");
    assert_eq!(seen["max_completion_tokens"], 16384);

    let mut own = user("hi");
    own["reasoning_effort"] = json!("high");
    own["max_tokens"] = json!(100);
    post_chat(&r.base, &own, &[]).await;
    let seen = r.t[0].last().body;
    assert_eq!(
        (&seen["reasoning_effort"], &seen["max_tokens"]),
        (&json!("high"), &json!(100))
    );
    // The client's legacy `max_tokens` is its limit: no second one is added beside it.
    assert_eq!(seen.get("max_completion_tokens"), None);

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
async fn a_tier_without_defaults_sends_none_of_its_own() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], |_| {}).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    let seen = r.t[0].last().body;
    assert_eq!(seen.get("reasoning_effort"), None);
    assert_eq!(seen.get("max_completion_tokens"), None);
}

#[tokio::test]
async fn failover_does_not_carry_the_previous_tiers_defaults() {
    let r = rig3(
        [Mode::Status(503, "{}"), Mode::Ok, Mode::Ok],
        small_defaults,
    )
    .await;
    let (status, body) = post_chat(&r.base, &user("hi"), &[]).await;
    assert_eq!((status, body["model"].as_str()), (200, Some("mid")));
    assert_eq!(r.t[0].last().body["reasoning_effort"], "none");
    let seen = r.t[1].last().body;
    assert_eq!(seen.get("reasoning_effort"), None);
    assert_eq!(seen.get("max_completion_tokens"), None);
}

#[tokio::test]
async fn failover_sends_the_next_tiers_own_defaults() {
    let r = rig3([Mode::Status(503, "{}"), Mode::Ok, Mode::Ok], |c| {
        small_defaults(c);
        c.tier[1].reasoning_effort = Some("low".into());
        c.tier[1].max_completion_tokens = Some(4000);
    })
    .await;
    post_chat(&r.base, &user("hi"), &[]).await;
    let seen = r.t[1].last().body;
    assert_eq!(
        (&seen["reasoning_effort"], &seen["max_completion_tokens"]),
        (&json!("low"), &json!(4000))
    );
}

#[tokio::test]
async fn the_responses_api_gets_them_in_its_own_form() {
    let r = rig3([Mode::Ok, Mode::Ok, Mode::Ok], small_defaults).await;
    post_responses(&r.base, &json!({"model": "x", "input": "hi"})).await;
    let seen = r.t[0].last();
    assert_eq!(seen.path, "/v1/responses");
    assert_eq!(seen.body["reasoning"], json!({"effort": "none"}));
    assert_eq!(seen.body["max_output_tokens"], 16384);
    assert_eq!(seen.body.get("reasoning_effort"), None);
    assert_eq!(seen.body.get("max_completion_tokens"), None);

    let own = json!({"model": "x", "input": "hi", "reasoning": {"summary": "auto"}, "max_output_tokens": 50});
    post_responses(&r.base, &own).await;
    let seen = r.t[0].last().body;
    assert_eq!(
        (&seen["reasoning"], &seen["max_output_tokens"]),
        (&json!({"summary": "auto"}), &json!(50))
    );
}

#[test]
fn bad_values_are_rejected_at_load() {
    let dir = TempDir::new();
    let toml = ladder_toml(["http://a", "http://b", "http://c"], &dir.log());
    let with = |line: &str| toml.replace("local = true\n", &format!("local = true\n{line}\n"));
    let load = |text: String| Config::from_toml(&text).and_then(|c| c.validate());
    let err = load(with("reasoning_effort = \"nnone\"")).unwrap_err();
    assert!(
        err.contains("reasoning_effort \"nnone\" must be one of none,"),
        "{err}"
    );
    let err = load(with("max_completion_tokens = 0")).unwrap_err();
    assert!(err.contains("max_completion_tokens must be > 0"), "{err}");
    load(with(
        "reasoning_effort = \"none\"\nmax_completion_tokens = 16384",
    ))
    .unwrap();
}
