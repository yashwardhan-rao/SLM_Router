//! The `x-slm-router-tier` / `-reason` / `-request-id` reply headers, and `slm-router ask`, which reads them.

mod common;
use common::*;
use slm_router::ask::ask;

/// Ask "hi" and return everything `ask` wrote.
async fn asked(
    url: &str,
    key: Option<&str>,
    model: &str,
    session: Option<&str>,
) -> Result<String, String> {
    let mut out = Vec::new();
    ask(url, key, "hi", model, session, &mut out).await?;
    Ok(String::from_utf8(out).unwrap())
}

fn route(h: &reqwest::header::HeaderMap) -> (String, String) {
    let get = |n: &str| h.get(n).map(|v| v.to_str().unwrap().to_string());
    (
        get("x-slm-router-tier").unwrap_or_default(),
        get("x-slm-router-reason").unwrap_or_default(),
    )
}

/// How many log rows carry the request id `id` (an `x-slm-router-request-id` header).
async fn logged(id: String, r: &Rig) -> usize {
    let rows = log_lines_wait(&r.dir.log(), 1).await;
    rows.iter().filter(|l| l["request_id"] == id).count()
}

fn request_id(resp: &reqwest::Response) -> String {
    resp.headers()["x-slm-router-request-id"]
        .to_str()
        .unwrap()
        .to_string()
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
    assert_eq!(logged(request_id(&resp), &r).await, 1);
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
    let id = request_id(&resp);
    assert!(resp.text().await.unwrap().contains("hello world!"));
    // A stream is logged once its body is delivered.
    assert_eq!(logged(id, &r).await, 1);
}

#[tokio::test]
async fn ask_prints_the_answer_and_its_route() {
    let r = rig(Mode::Ok, Mode::Ok, |_| {}).await;
    let out = asked(&r.base, None, "auto", Some("s-1")).await.unwrap();
    assert!(
        out.starts_with("hello\ntier=local reason=default failed_over=false "),
        "{out}"
    );
    assert!(out.ends_with(" s\n"), "{out}");
    let log = log_lines_wait(&r.dir.log(), 1).await;
    assert_eq!(
        (
            log[0]["session_id"].as_str(),
            log[0]["session_source"].as_str()
        ),
        (Some("s-1"), Some("header"))
    );

    // A trailing /v1 on the URL is fine, and `--model` forces a tier.
    let out = asked(&format!("{}/v1/", r.base), None, "cloud", None)
        .await
        .unwrap();
    assert!(
        out.contains("tier=cloud reason=forced failed_over=false"),
        "{out}"
    );
}

#[tokio::test]
async fn ask_prints_a_streamed_answer_and_reports_a_stream_that_dies() {
    let r = rig(Mode::Sse(&[HELLO, USAGE]), Mode::Ok, |_| {}).await;
    let out = asked(&r.base, None, "auto", None).await.unwrap();
    assert!(
        out.starts_with("hello world!\ntier=local reason=default "),
        "{out}"
    );

    let r = rig(Mode::SseDies, Mode::Ok, |_| {}).await;
    let mut out = Vec::new();
    let e = ask(&r.base, None, "hi", "auto", None, &mut out)
        .await
        .unwrap_err();
    assert_eq!(String::from_utf8(out).unwrap(), "partial text\n");
    assert!(e.contains("upstream connection lost mid-stream"), "{e}");
}

#[tokio::test]
async fn ask_says_when_an_answer_was_cut_off_at_the_output_limit() {
    const CUT: &str =
        r#"{"choices":[{"delta":{"content":"Is the problem"},"finish_reason":"length"}]}"#;
    let r = rig(Mode::Sse(&[CUT]), Mode::Ok, |_| {}).await;
    let out = asked(&r.base, None, "auto", None).await.unwrap();
    assert!(
        out.starts_with("Is the problem\n(cut off: the model reached its output limit"),
        "{out}"
    );
    // A normal end says nothing of the kind.
    let r = rig(Mode::Sse(&[HELLO]), Mode::Ok, |_| {}).await;
    let out = asked(&r.base, None, "auto", None).await.unwrap();
    assert!(!out.contains("cut off"), "{out}");
}

#[tokio::test]
async fn ask_flags_a_failover() {
    let r = rig(Mode::Status(500, "boom"), Mode::Ok, |_| {}).await;
    let out = asked(&r.base, None, "auto", None).await.unwrap();
    assert!(
        out.contains("tier=cloud reason=local_unavailable failed_over=true"),
        "{out}"
    );
}

#[tokio::test]
async fn ask_reports_errors_with_their_status() {
    let err = r#"{"error":{"message":"model is too busy","type":"x"}}"#;
    let r = rig(Mode::Status(400, err), Mode::Ok, |_| {}).await;
    let e = asked(&r.base, None, "local", None).await.unwrap_err();
    assert_eq!(e, "HTTP 400: model is too busy");

    // A key the router does not accept: the router's own 401.
    let r = rig(Mode::Ok, Mode::Ok, |c| {
        c.server.api_key = Some("right".into())
    })
    .await;
    let e = asked(&r.base, Some("wrong"), "auto", None)
        .await
        .unwrap_err();
    assert!(e.starts_with("HTTP 401: "), "{e}");
    assert!(asked(&r.base, Some("right"), "auto", None).await.is_ok());

    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    let e = asked(&url, None, "auto", None).await.unwrap_err();
    assert!(
        e.contains("no router answers at") && e.contains("slm-router start"),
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
