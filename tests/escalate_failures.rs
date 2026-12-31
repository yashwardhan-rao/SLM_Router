//! `answer_check = "escalate"`: whatever goes wrong, the client keeps the local answer.

mod common;
use common::*;
use serde_json::{Value, json};
use std::time::Duration;

#[tokio::test]
async fn a_check_that_gives_no_score_keeps_the_local_answer() {
    let broken = Up {
        check_status: 500,
        ..WEAK
    };
    let mumbles = Up { p_no: None, ..WEAK };
    let cut = Up {
        finish: "length",
        ..WEAK
    };
    for local in [broken, mumbles, cut] {
        let p = pair(local, WEAK, |_| {}).await;
        let (status, text, h) = ask(&p.base, &user("hi")).await;
        assert_eq!(
            (status, text.as_str(), h[2].as_str()),
            (200, "from local", "unchecked")
        );
        assert_eq!(p.cloud.count(), 0);
    }
}

#[tokio::test]
async fn a_higher_tier_that_fails_leaves_the_client_the_local_answer() {
    let down = Up {
        status: 500,
        ..WEAK
    };
    let refused = Up {
        status: 401,
        ..WEAK
    };
    let slow = Up {
        delay_ms: 60_000,
        ..WEAK
    };
    for mid in [down, refused, slow] {
        let r = three([WEAK, mid, WEAK], |_| {}).await;
        let (status, text, h) = ask(&r.base, &user("hi")).await;
        assert_eq!((status, text.as_str()), (200, "from small"));
        assert_eq!(h, ["small", "default", "escalation-failed"]);
        // One step up only: the top tier is not tried after the middle one fails.
        assert_eq!((r.t[1].count(), r.t[2].count()), (1, 0));
        let l = &log_lines_wait(&r.dir.log(), 1).await[0];
        assert_eq!(
            (&l["escalation"], &l["tier"]),
            (&json!("failed"), &json!("small"))
        );
        assert_eq!((&l["status"], &l["outcome"]), (&json!(200), &json!("ok")));
        assert!(l["discarded_tier"].is_null(), "{l}");
    }
}

#[tokio::test]
async fn an_open_breaker_above_is_not_called() {
    let r = three(
        [
            WEAK,
            Up {
                status: 500,
                ..WEAK
            },
            WEAK,
        ],
        |_| {},
    )
    .await;
    for q in ["a", "b", "c"] {
        let (status, text, h) = ask(&r.base, &user(q)).await;
        assert_eq!(
            (status, text.as_str(), h[2].as_str()),
            (200, "from small", "escalation-failed")
        );
    }
    // Two failures open the middle tier's breaker.
    assert_eq!((r.t[1].count(), r.t[2].count()), (2, 0));
}

#[tokio::test]
async fn a_cut_off_cloud_answer_is_not_used_but_its_cost_is_counted() {
    let cut = Up {
        finish: "length",
        ..WEAK
    };
    let r = three([WEAK, cut, WEAK], |_| {}).await;
    assert_eq!(ask(&r.base, &user("hi")).await.1, "from small");
    let l = &log_lines_wait(&r.dir.log(), 1).await[0];
    assert_eq!(
        (&l["discarded_tier"], &l["escalation"]),
        (&json!("mid"), &json!("failed"))
    );
    // mid is $1 / $2 and top $3 / $15: (100*3 + 50*15) - (100*1 + 50*2), per million.
    let saved = l["saved_usd"].as_f64().unwrap();
    assert!((saved - 0.00085).abs() < 1e-12, "{saved}");
    let rows: Value = reqwest::get(format!("{}/api/requests", r.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!((rows[0]["spent_usd"].as_f64().unwrap() - 0.0002).abs() < 1e-12);
}

#[tokio::test]
async fn a_client_that_leaves_during_the_escalation_is_logged_with_the_local_work() {
    let slow = Up {
        delay_ms: 60_000,
        ..WEAK
    };
    let r = three([WEAK, slow, WEAK], |c| {
        c.tier[1].first_byte_timeout_ms = None
    })
    .await;
    let client = reqwest::Client::builder().timeout(Duration::from_millis(500));
    let url = format!("{}/v1/chat/completions", r.base);
    let sent = client.build().unwrap().post(url).json(&user("hi")).send();
    assert!(sent.await.is_err());
    let l = &log_lines_wait(&r.dir.log(), 1).await[0];
    assert_eq!(
        (&l["status"], &l["outcome"]),
        (&json!(499), &json!("client_disconnect"))
    );
    assert_eq!(
        (&l["tier"], &l["escalation"]),
        (&json!("small"), &json!("failed"))
    );
    assert_eq!(
        (&l["prompt_tokens"], &l["completion_tokens"]),
        (&json!(100), &json!(50))
    );
}
