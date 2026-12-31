//! `answer_check = "escalate"`: a weak local answer is re-asked higher up; how it is logged,
//! counted and configured.

mod common;
use common::*;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

#[tokio::test]
async fn a_weak_answer_is_replaced_by_the_cloud_and_the_session_pinned_there() {
    let p = pair(WEAK, WEAK, |_| {}).await;
    let (status, text, h) = ask(&p.base, &user("hi")).await;
    assert_eq!((status, text.as_str()), (200, "from cloud"));
    assert_eq!(h, ["cloud", "answer_check", "escalated"]);
    // The cloud is sent the client's question, never the local answer or the check.
    assert_eq!(p.cloud.count(), 1);
    assert_eq!(p.cloud.seen(0)["messages"], user("hi")["messages"]);
    assert_eq!(p.cloud.seen(0)["model"], "cloud-test");
    assert_eq!(p.local.count(), 2);
    let l = &log_lines_wait(&p.dir.log(), 1).await[0];
    assert_eq!((&l["v"], &l["check_score"]), (&json!(3), &json!(0.9)));
    assert_eq!(
        (&l["target"], &l["tier"]),
        (&json!("cloud"), &json!("cloud"))
    );
    assert_eq!(
        (&l["escalation"], &l["failed_over"]),
        (&json!("replaced"), &json!(false))
    );
    assert_eq!(l["discarded_tier"], "local");
    assert_eq!(l["discarded_prompt_tokens"], 100);
    assert_eq!(l["discarded_completion_tokens"], 50);
    assert_eq!(l["saved_usd"], 0.0, "an escalated request is no saving");
    let follow = json!({"model": "m", "messages": [{"role": "user", "content": "hi"},
        {"role": "assistant", "content": "from cloud"}, {"role": "user", "content": "why?"}]});
    assert_eq!(ask(&p.base, &follow).await.2, ["cloud", "pinned", ""]);
}

#[tokio::test]
async fn an_answer_below_the_threshold_is_kept() {
    let fine = Up {
        p_no: Some(0.799),
        ..WEAK
    };
    let p = pair(fine, WEAK, |_| {}).await;
    let (_, text, h) = ask(&p.base, &user("hi")).await;
    assert_eq!(text, "from local");
    assert_eq!(h, ["local", "default", "kept"]);
    let l = &log_lines_wait(&p.dir.log(), 1).await[0];
    assert!(l["escalation"].is_null() && l["discarded_tier"].is_null());
    assert!(l["saved_usd"].as_f64().unwrap() > 0.0);
    assert_eq!(p.cloud.count(), 0);
    // At the threshold it moves.
    let at = Up {
        p_no: Some(0.8),
        ..WEAK
    };
    let p = pair(at, WEAK, |_| {}).await;
    assert_eq!(ask(&p.base, &user("hi")).await.2[2], "escalated");
}

#[tokio::test]
async fn three_tiers_move_one_step_and_stats_count_it() {
    let r = three([WEAK; 3], |_| {}).await;
    assert_eq!(
        ask(&r.base, &user("hi")).await.2,
        ["mid", "answer_check", "escalated"]
    );
    assert_eq!((r.t[1].count(), r.t[2].count()), (1, 0));
    let log = log_lines_wait(&r.dir.log(), 1).await[0].to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let cfg = slm_router::config::Config::from_toml(&ladder_toml(
        ["http://a", "http://b", "http://c"],
        &r.dir.log(),
    ))
    .unwrap();
    let s = slm_router::stats::summarize(log.as_bytes(), now, None).priced(&cfg.ladder(), now);
    assert_eq!((s.requests, s.cloud, s.skipped_lines), (1, 1, 0));
    assert_eq!(
        (s.escalated, s.escalation_failed, s.tokens_kept_local),
        (1, 0, 0)
    );
    assert!((s.spend.spent_usd.unwrap() - 0.0002).abs() < 1e-12);
    // Two local tiers: the next one up is local, and its answer is not checked again.
    let r = three([WEAK; 3], |c| c.tier[1].local = true).await;
    assert_eq!(ask(&r.base, &user("hi")).await.0, 200);
    assert_eq!((r.t[1].count(), r.t[2].count()), (1, 0));
}

#[test]
fn escalate_needs_a_threshold_in_range_and_warns_when_it_cannot_act() {
    let load = |routing: &str, local_top: bool| {
        let tiers = if local_top {
            "[[tier]]\nname = \"a\"\nbase_url = \"http://a\"\nmodel = \"m\"\nlocal = true\n"
        } else {
            "[local]\nbase_url = \"http://a\"\nmodel = \"m\"\n\
             [cloud]\nbase_url = \"http://b\"\nmodel = \"m\"\napi_key_env = \"X\"\n"
        };
        slm_router::config::Config::from_toml(&format!("{tiers}[routing]\n{routing}\n"))
    };
    let on = "answer_check = \"escalate\"\nanswer_check_threshold = 0.8";
    assert!(load("answer_check = \"escalate\"", false).is_err());
    for bad in ["0.0", "1.5", "-0.1", "nan"] {
        let r = format!("answer_check = \"escalate\"\nanswer_check_threshold = {bad}");
        assert!(load(&r, false).is_err(), "{bad}");
    }
    assert!(load(on, false).unwrap().warnings().is_empty());
    let alone = load(on, true).unwrap().warnings();
    assert!(alone[0].contains("never escalates"), "{alone:?}");
    let mut narrowed = load(on, false).unwrap();
    narrowed.server.policy = slm_router::routing::Policy::LocalOnly;
    assert!(narrowed.warnings()[0].contains("never escalates"));
}
