//! The router without a held window: `ask` answering when no router is running.
//! These run the real binary, so the glue in `main.rs` is covered too.

mod common;
use common::*;
use std::process::{Command, Output};

/// A config with one local tier at `upstream`, bound to a port nothing listens on.
fn config_file(dir: &TempDir, upstream: &str) -> std::path::PathBuf {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let text = format!(
        "[server]\nbind = \"127.0.0.1:{port}\"\n[log]\npath = {:?}\n\
         [[tier]]\nname = \"local\"\nbase_url = \"{upstream}\"\nmodel = \"m\"\nlocal = true\n",
        dir.log().to_str().unwrap()
    );
    let p = dir.0.join("slm-router.toml");
    std::fs::write(&p, text).unwrap();
    p
}

/// Run the binary off the test's runtime, which also serves the fake upstreams.
async fn run(args: Vec<std::ffi::OsString>) -> Output {
    let exe = env!("CARGO_BIN_EXE_slm-router");
    let run = move || Command::new(exe).args(args).output().unwrap();
    tokio::task::spawn_blocking(run).await.unwrap()
}

#[tokio::test]
async fn ask_answers_through_its_own_router_when_none_is_running() {
    let up = fake(Mode::Ok, "local").await;
    let dir = TempDir::new();
    let cfg = config_file(&dir, &up.url);
    let out = run(vec![
        "ask".into(),
        "--config".into(),
        cfg.into(),
        "hi".into(),
    ])
    .await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(
        stdout.starts_with("hello\ntier=local reason=default"),
        "{stdout}"
    );
    assert!(stderr.contains("no router is running"), "{stderr}");
    assert_eq!(up.count(), 1);
    // The process exits right after the answer; its request must still be in the log.
    assert_eq!(log_lines(&dir.log()).len(), 1);
}
