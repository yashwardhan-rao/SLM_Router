//! `routing.context_turns`: a short follow-up in a hard conversation is scored with the turns
//! before it, even when no pin carries the conversation (a new session id on every turn).

mod common;
use common::*;
use serde_json::{Value, json};

fn conversation() -> Value {
    json!({"model": "slm-router/auto", "messages": [
        {"role": "user", "content": "Prove that the halting problem is undecidable, step by step."},
        {"role": "assistant", "content": "Assume a decider H exists..."},
        {"role": "user", "content": "why?"}
    ]})
}

#[tokio::test]
async fn a_follow_up_routes_with_the_hard_turn_before_it() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    post_chat(&r.base, &conversation(), &[("x-session-id", "a")]).await;
    assert_eq!(
        r.local.count(),
        1,
        "off by default: \"why?\" alone looks easy"
    );

    let r = rig(Mode::Ok, Mode::Ok, |c| c.routing.context_turns = 1).await;
    let (status, _) = post_chat(&r.base, &conversation(), &[("x-session-id", "b")]).await;
    assert_eq!((status, r.cloud.count()), (200, 1));
    let l = &log_lines(&r.dir.log())[0];
    assert_eq!(
        (l["pinned"].as_bool(), l["reason"].as_str()),
        (Some(false), Some("complexity"))
    );
}

#[tokio::test]
async fn responses_requests_route_with_earlier_turns_too() {
    let r = rig(Mode::Ok, Mode::Ok, |c| c.routing.context_turns = 1).await;
    let body = json!({"model": "slm-router/auto", "input": [
        {"role": "user", "content": [{"type": "input_text",
            "text": "Prove that the halting problem is undecidable, step by step."}]},
        {"role": "assistant", "content": [{"type": "output_text", "text": "Assume H exists..."}]},
        {"role": "user", "content": "why?"}
    ]});
    let resp = reqwest::Client::new()
        .post(format!("{}/v1/responses", r.base))
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(r.cloud.count(), 1);
    assert_eq!(
        log_lines(&r.dir.log())[0]["reason"].as_str(),
        Some("complexity")
    );
}
