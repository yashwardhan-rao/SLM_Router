//! `answer_check = "escalate"`: what may never reach the cloud, however weak the local answer.

mod common;
use common::*;
use serde_json::{Value, json};
use slm_router::{config::Config, routing::Policy};

/// Sends `body` and asserts the client got the local answer and the cloud received nothing.
async fn stays(tweak: impl FnOnce(&mut Config), body: Value, headers: &[(&str, &str)]) -> Value {
    let p = pair(WEAK, WEAK, tweak).await;
    let (status, reply) = post_chat(&p.base, &body, headers).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["choices"][0]["message"]["content"], "from local");
    // Such a request is only logged, so the check runs after the reply; wait for it too.
    let line = log_lines_wait(&p.dir.log(), 1).await[0].clone();
    assert_eq!(p.cloud.count(), 0, "the cloud was called for {body}");
    assert_eq!(line["target"], "local");
    assert!(line["escalation"].is_null() && line["v"] == 3, "{line}");
    line
}

#[tokio::test]
async fn private_content_is_never_escalated() {
    let l = stays(|_| {}, user("my DB_PASSWORD=hunter2abc is it strong?"), &[]).await;
    assert_eq!(l["policy"], "local-only");
    // Still checked, on the local tier, as `log` would.
    assert_eq!(l["check_score"], 0.9);
    let personal = |c: &mut Config| c.routing.detect_personal_data = true;
    stays(personal, user("write to jane@acme.com"), &[]).await;
    let cues = |c: &mut Config| c.routing.private_cues = vec!["project falcon".into()];
    stays(cues, user("summarise project falcon"), &[]).await;
}

#[tokio::test]
async fn a_forced_local_model_is_never_escalated() {
    {
        let model = "slm-router/local";
        let mut body = user("hi");
        body["model"] = json!(model);
        let l = stays(|_| {}, body, &[]).await;
        assert_eq!(l["reason"], "forced");
    }
}

#[tokio::test]
async fn a_local_only_policy_is_never_escalated() {
    let l = stays(|_| {}, user("hi"), &[("x-router-policy", "local-only")]).await;
    assert_eq!(l["policy"], "local-only");
    stays(|c| c.server.policy = Policy::LocalOnly, user("hi"), &[]).await;
}

#[tokio::test]
async fn a_tier_forced_by_name_and_a_private_request_between_local_tiers_stay() {
    let forced = three([WEAK; 3], |_| {}).await;
    let mut body = user("hi");
    body["model"] = json!("slm-router/small");
    assert_eq!(post_chat(&forced.base, &body, &[]).await.0, 200);
    let private = three([WEAK; 3], |c| c.tier[1].local = true).await;
    post_chat(&private.base, &user("DB_PASSWORD=hunter2abc ok?"), &[]).await;
    for r in [forced, private] {
        log_lines_wait(&r.dir.log(), 1).await;
        assert_eq!((r.t[1].count(), r.t[2].count()), (0, 0));
    }
}

#[tokio::test]
async fn streams_and_requests_the_check_cannot_judge_are_not_escalated() {
    let system = json!({"model": "m", "messages": [{"role": "system", "content": "s"},
                                                    {"role": "user", "content": "hi"}]});
    let follow = json!({"model": "m", "messages": [{"role": "user", "content": "a"},
        {"role": "assistant", "content": "b"}, {"role": "user", "content": "why?"}]});
    let mut two = user("hi");
    two["n"] = json!(2);
    let mut stream = user("hi");
    stream["stream"] = json!(true);
    let responses = json!({"model": "m", "input": "hi"});
    for (path, body) in [
        ("chat/completions", system),
        ("chat/completions", follow),
        ("chat/completions", two),
        ("chat/completions", stream),
        ("responses", responses),
    ] {
        let p = pair(WEAK, WEAK, |_| {}).await;
        let url = format!("{}/v1/{path}", p.base);
        let r = reqwest::Client::new().post(url).json(&body).send();
        let r = r.await.unwrap();
        assert!(r.headers().get("x-slm-router-answer-check").is_none());
        assert!(r.text().await.unwrap().contains("from local"));
        let l = &log_lines_wait(&p.dir.log(), 1).await[0];
        assert!(l["escalation"].is_null(), "{l}");
        assert_eq!(p.cloud.count(), 0, "{body}");
    }
}

#[tokio::test]
async fn off_and_log_never_call_the_cloud_and_add_no_header() {
    use slm_router::routing::AnswerCheck;
    for mode in [AnswerCheck::Off, AnswerCheck::Log] {
        let p = pair(WEAK, WEAK, |c| c.routing.answer_check = mode).await;
        let r = reqwest::Client::new()
            .post(format!("{}/v1/chat/completions", p.base))
            .json(&user("hi"))
            .send()
            .await
            .unwrap();
        assert!(r.headers().get("x-slm-router-answer-check").is_none());
        assert!(r.text().await.unwrap().contains("from local"));
        let l = &log_lines_wait(&p.dir.log(), 1).await[0];
        assert!(l.get("escalation").is_none(), "{l}");
        assert_eq!(p.cloud.count(), 0);
    }
}
