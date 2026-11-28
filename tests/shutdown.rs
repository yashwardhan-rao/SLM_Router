//! SIGTERM (systemd, `docker stop`) lets an open request finish and log before exit.
//! Unix only: Windows has no SIGTERM, and Ctrl+C cannot be sent to one child there.
#![cfg(unix)]

mod common;
use common::*;
use std::process::{Command, Stdio};
use std::time::Duration;

#[tokio::test]
async fn sigterm_drains_an_open_request_and_logs_it() {
    // The body arrives 500 ms after the headers, so the request is in flight when the signal lands.
    let local = fake(Mode::SlowBody, "local").await;
    let dir = TempDir::new();
    let cfg = dir.0.join("cfg.toml");
    std::fs::write(
        &cfg,
        format!(
            "[local]\nbase_url = \"{}\"\nmodel = \"m\"\n[cloud]\nbase_url = \"{}\"\nmodel = \"c\"\n\
             api_key_env = \"SLMR_TEST_KEY\"\n[log]\npath = {:?}\n",
            local.url,
            dead_url(),
            dir.log().to_str().unwrap()
        ),
    )
    .unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let base = format!("http://127.0.0.1:{port}");
    let mut child = Command::new(env!("CARGO_BIN_EXE_slm-router"))
        .args(["serve", "--config", cfg.to_str().unwrap()])
        .args(["--bind", &format!("127.0.0.1:{port}")])
        .env("SLMR_TEST_KEY", "sk-test")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let http = reqwest::Client::new();
    let mut up = false;
    for _ in 0..100 {
        if http.get(format!("{base}/v1/models")).send().await.is_ok() {
            up = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(up, "router never came up");

    let req = tokio::spawn(async move {
        let (status, _) = post_chat(&base, &user("hi"), &[]).await;
        status
    });
    eventually("the upstream saw the request", || local.count() == 1).await;
    let kill = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(kill.success());

    assert_eq!(req.await.unwrap(), 200, "the open request was cut off");
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("shutting down"));
    assert_eq!(log_lines(&dir.log()).len(), 1, "the request was not logged");
}
