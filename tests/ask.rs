//! The `x-slm-router-tier` / `-reason` reply headers, and `slm-router ask`, which reads them.

mod common;
use common::*;
use slm_router::ask::ask;

fn route(h: &reqwest::header::HeaderMap) -> (String, String) {
    let get = |n: &str| h.get(n).map(|v| v.to_str().unwrap().to_string());
    (
        get("x-slm-router-tier").unwrap_or_default(),
        get("x-slm-router-reason").unwrap_or_default(),
    )
}

#[tokio::test]
async fn full_replies_name_the_tier_that_finally_answered() {
    let r = rig(Mode::Status(500, "boom"), Mode::Ok, |_| {}).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", r.base))
        .json(&user("hi"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(
        route(resp.headers()),
        ("cloud".into(), "local_unavailable".into())
    );
}

#[tokio::test]
async fn streamed_replies_carry_the_route_headers_too() {
    let r = rig(Mode::Sse(&[HELLO]), Mode::Ok, |_| {}).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", r.base))
        .json(&stream_req())
        .send()
        .await
        .unwrap();
    assert_eq!(route(resp.headers()), ("local".into(), "default".into()));
    assert!(resp.text().await.unwrap().contains("hello world!"));
}

#[tokio::test]
async fn ask_prints_the_answer_and_its_route() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let out = ask(&r.base, None, "hi", "auto", Some("s-1")).await.unwrap();
    assert!(
        out.starts_with("hello\ntier=local reason=default failed_over=false "),
        "{out}"
    );
    assert!(out.ends_with(" s"), "{out}");
    let log = log_lines_wait(&r.dir.log(), 1).await;
    assert_eq!(
        (
            log[0]["session_id"].as_str(),
            log[0]["session_source"].as_str()
        ),
        (Some("s-1"), Some("header"))
    );

    // A trailing /v1 on the URL is fine, and `--model` forces a tier.
    let out = ask(&format!("{}/v1/", r.base), None, "hi", "cloud", None)
        .await
        .unwrap();
    assert!(
        out.contains("tier=cloud reason=forced failed_over=false"),
        "{out}"
    );
}

#[tokio::test]
async fn ask_flags_a_failover() {
    let r = rig(Mode::Status(500, "boom"), Mode::Ok, |_| {}).await;
    let out = ask(&r.base, None, "hi", "auto", None).await.unwrap();
    assert!(
        out.contains("tier=cloud reason=local_unavailable failed_over=true"),
        "{out}"
    );
}

#[tokio::test]
async fn ask_reports_errors_with_their_status() {
    let err = r#"{"error":{"message":"model is too busy","type":"x"}}"#;
    let r = rig(Mode::Status(400, err), Mode::Ok, |_| {}).await;
    let e = ask(&r.base, None, "hi", "local", None).await.unwrap_err();
    assert_eq!(e, "HTTP 400: model is too busy");

    // A key the router does not accept: the router's own 401.
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.server.api_key = Some("right".into())
    })
    .await;
    let e = ask(&r.base, Some("wrong"), "hi", "auto", None)
        .await
        .unwrap_err();
    assert!(e.starts_with("HTTP 401: "), "{e}");
    assert!(
        ask(&r.base, Some("right"), "hi", "auto", None)
            .await
            .is_ok()
    );

    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    let e = ask(&url, None, "hi", "auto", None).await.unwrap_err();
    assert!(
        e.contains("no router answers at") && e.contains("slm-router serve"),
        "{e}"
    );
}

#[test]
fn the_cli_takes_the_question_and_defaults_to_auto() {
    use clap::Parser;
    use slm_router::cli::{Cli, Command};
    let args = ["slm-router", "ask", "why?", "--session", "s", "--url", "u"];
    let Command::Ask {
        text,
        model,
        session,
        url,
        ..
    } = Cli::try_parse_from(args).unwrap().command
    else {
        panic!("expected ask")
    };
    let got = (text.as_str(), model.as_str(), session, url);
    assert_eq!(got, ("why?", "auto", Some("s".into()), Some("u".into())));
}
