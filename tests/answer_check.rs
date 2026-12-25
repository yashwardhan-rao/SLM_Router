//! `routing.answer_check = "log"`: a background check of local answers, seen only in the log.

mod common;
use common::*;
use serde_json::{Value, json};
use std::time::Duration;

#[tokio::test]
async fn a_local_answer_is_checked_and_only_the_log_shows_it() {
    let c = router(GOOD, |_| {}).await;
    let (status, reply) = post_chat(&c.base, &user("Capital of France?"), &[]).await;
    assert_eq!(status, 200);
    assert_eq!(reply["choices"][0]["message"]["content"], "Paris");
    let l = &log_lines_wait(&c.dir.log(), 1).await[0];
    assert_eq!((&l["v"], &l["check_score"]), (&json!(2), &json!(0.75)));
    let seen = seen(&c);
    assert_eq!(seen.len(), 2);
    assert!(seen[0].get("logprobs").is_none(), "{}", seen[0]);
    let prompt = "Below are a request and an assistant's answer. Is the answer correct and complete? \
                  Reply with one word, YES or NO.\n\n<request>\nCapital of France?\n</request>\n\n\
                  <answer>\nParis\n</answer>";
    let want = json!({"model": "llama-test", "messages": [{"role": "user", "content": prompt}],
                      "max_tokens": 1, "temperature": 0, "reasoning_effort": "none",
                      "logprobs": true, "top_logprobs": 20});
    assert_eq!(seen[1], want);
}

#[tokio::test]
async fn a_stream_ends_before_its_check_does() {
    let slow = Model {
        check_ms: 600,
        ..GOOD
    };
    let c = router(slow, |_| {}).await;
    let (status, _, body) = fetch(&c.base, &stream_req(), &[]).await;
    assert_eq!(status, 200);
    assert!(body.ends_with("data: [DONE]\n\n"), "{body}");
    assert!(
        log_lines(&c.dir.log()).is_empty(),
        "the check is still running"
    );
    let l = &log_lines_wait(&c.dir.log(), 1).await[0];
    assert_eq!(l["check_score"], 0.75);
    assert!(l["total_ms"].as_u64().unwrap() < 600, "{l}");
    let check = seen(&c)[1]["messages"][0]["content"].to_string();
    assert!(check.contains("Paris"), "{check}");
}

#[tokio::test]
async fn a_failed_check_is_only_a_missing_score() {
    let broken = Model {
        check_status: 500,
        ..GOOD
    };
    let hangs = Model {
        check_ms: 60_000,
        ..GOOD
    };
    for m in [broken, hangs] {
        // One failure would open this breaker, were checks counted by it.
        let c = router(m, |c| {
            let l = c.local.as_mut().unwrap();
            l.breaker_failures = 1;
            if m.check_ms > 0 {
                l.first_byte_timeout_ms = 300;
            }
        })
        .await;
        assert_eq!(post_chat(&c.base, &user("hi"), &[]).await.0, 200);
        let l = &log_lines_wait(&c.dir.log(), 1).await[0];
        assert!(l["check_score"].is_null() && l["v"] == 2, "{l}");
        assert_eq!(l["outcome"], "ok");
        let health: Value = reqwest::get(format!("{}/health", c.base))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["tiers"][0]["circuit"], "closed", "{health}");
        assert_eq!(seen(&c).len(), 2);
    }
}

/// Sends `body` and asserts it is logged as version 2 with a null score, and never checked.
async fn unchecked(m: Model, path: &str, body: Value, target: &str) {
    let c = router(m, |c| c.routing.local_supports_tools = true).await;
    let r = reqwest::Client::new()
        .post(format!("{}/v1/{path}", c.base))
        .json(&body);
    r.send().await.unwrap().text().await.unwrap();
    let l = &log_lines_wait(&c.dir.log(), 1).await[0];
    assert!(
        l["v"] == 2 && l.get("check_score") == Some(&Value::Null),
        "{l}"
    );
    assert_eq!(l["target"], target, "skipped for the wrong reason: {body}");
    assert_eq!(seen(&c).len(), 1, "checked: {body}");
}

#[tokio::test]
async fn answers_the_check_cannot_judge_are_skipped() {
    let chat = "chat/completions";
    let cut = Model {
        finish: "length",
        ..GOOD
    };
    unchecked(cut, chat, user("hi"), "local").await;
    unchecked(cut, chat, stream_req(), "local").await;
    let mut tools = user("hi");
    tools["tools"] = json!([{"type": "function", "function": {"name": "f"}}]);
    unchecked(GOOD, chat, tools, "local").await;
    let mut cloud = user("hi");
    cloud["model"] = json!("slm-router/cloud");
    unchecked(GOOD, chat, cloud, "cloud").await;
    let mut turns = user("hi");
    turns["messages"] = json!([{"role": "user", "content": "a"}, {"role": "assistant", "content": "b"},
                               {"role": "user", "content": "why?"}]);
    unchecked(GOOD, chat, turns, "local").await;
    unchecked(GOOD, chat, user(&"word ".repeat(1000)), "local").await;
    unchecked(
        GOOD,
        "responses",
        json!({"model": "m", "input": "hi"}),
        "local",
    )
    .await;
}

#[tokio::test]
async fn no_check_starts_while_another_request_is_running() {
    let c = router(GOOD, |_| {}).await;
    let (slow, _) = tokio::join!(user_after(&c, "slow", 0), user_after(&c, "hi", 60));
    assert_eq!(slow, 200);
    let lines = log_lines_wait(&c.dir.log(), 2).await;
    // "hi" finished while "slow" ran; "slow" finished alone.
    assert_eq!(
        (&lines[0]["check_score"], &lines[1]["check_score"]),
        (&Value::Null, &json!(0.75))
    );
}

async fn user_after(c: &Checked, text: &str, ms: u64) -> u16 {
    tokio::time::sleep(Duration::from_millis(ms)).await;
    post_chat(&c.base, &user(text), &[]).await.0
}

#[tokio::test]
async fn stats_reads_a_log_of_both_versions() {
    let c = router(GOOD, |_| {}).await;
    post_chat(&c.base, &user("hi"), &[]).await;
    let mut log = log_lines_wait(&c.dir.log(), 1).await[0].to_string();
    log.push_str(&format!(
        "\n{}\n",
        line(10, "local", false, (1, 1), None, 5)
    ));
    let s = slm_router::stats::summarize(log.as_bytes(), u64::MAX, None);
    assert_eq!((s.requests, s.skipped_lines), (2, 0));
}

#[test]
fn a_shutdown_during_the_check_still_logs_the_request() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let hangs = Model {
        check_ms: 60_000,
        ..GOOD
    };
    let c = rt.block_on(async {
        let c = router(hangs, |_| {}).await;
        post_chat(&c.base, &user("hi"), &[]).await;
        eventually("the check to start", || seen(&c).len() == 2).await;
        c
    });
    assert!(log_lines(&c.dir.log()).is_empty());
    drop(rt);
    let lines = log_lines(&c.dir.log());
    assert_eq!(lines.len(), 1);
    assert!(lines[0]["check_score"].is_null() && lines[0]["status"] == 200);
}
