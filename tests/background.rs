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

/// Stops the background router even when an assertion fails first.
struct Stopper(std::path::PathBuf);

impl Drop for Stopper {
    fn drop(&mut self) {
        let exe = env!("CARGO_BIN_EXE_slm-router");
        let _ = Command::new(exe)
            .arg("stop")
            .arg("--config")
            .arg(&self.0)
            .output();
    }
}

fn said(o: &Output) -> String {
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    format!("{out}{err}")
}

#[tokio::test]
async fn start_status_ask_and_stop_run_the_router_in_the_background() {
    let up = fake(Mode::Ok, "local").await;
    let dir = TempDir::new();
    let cfg = config_file(&dir, &up.url);
    let _stopper = Stopper(cfg.clone());
    // Ignored with [[tier]], which `start` must say in this window, not only in its log.
    let ignored = "[routing]\nlocal_supports_tools = true\n";
    std::fs::write(
        &cfg,
        ignored.to_owned() + &std::fs::read_to_string(&cfg).unwrap(),
    )
    .unwrap();
    let cmd = |c: &str| vec![c.into(), "--config".into(), cfg.clone().into_os_string()];

    let started = run(cmd("start")).await;
    assert!(started.status.success(), "{}", said(&started));
    assert!(said(&started).contains("Started"), "{}", said(&started));
    assert_eq!(said(&started).matches("are ignored with").count(), 1);
    let status = said(&run(cmd("status")).await);
    assert!(status.contains("Running in the background"), "{status}");
    assert!(said(&run(cmd("start")).await).contains("already running"));

    let mut ask = cmd("ask");
    ask.push("hi".into());
    let asked = run(ask).await;
    assert!(
        said(&asked).starts_with("hello\ntier=local"),
        "{}",
        said(&asked)
    );
    assert!(
        !said(&asked).contains("no router is running"),
        "it must use the background router"
    );

    let stopped = said(&run(cmd("stop")).await);
    assert!(stopped.contains("Stopped the router"), "{stopped}");
    let gone = run(cmd("status")).await;
    assert!(said(&gone).contains("Not running"), "{}", said(&gone));
    assert_eq!(
        gone.status.code(),
        Some(3),
        "scripts test for not running with exit 3"
    );
    assert!(said(&run(cmd("stop")).await).contains("not running"));
}

#[tokio::test]
async fn restart_starts_a_stopped_router_replaces_a_running_one_and_keeps_it_on_a_bad_config() {
    let up = fake(Mode::Ok, "local").await;
    let dir = TempDir::new();
    let cfg = config_file(&dir, &up.url);
    let _stopper = Stopper(cfg.clone());
    let cmd = |c: &str| vec![c.into(), "--config".into(), cfg.clone().into_os_string()];
    let pid = || std::fs::read_to_string(dir.0.join("slm-router.pid")).unwrap();

    let first = said(&run(cmd("restart")).await);
    assert!(
        first.contains("was not running") && first.contains("Started"),
        "{first}"
    );
    let old = pid();
    let second = said(&run(cmd("restart")).await);
    assert!(
        second.contains(&format!("Stopped the router (process {old})")),
        "{second}"
    );
    assert!(second.contains("Started") && pid() != old, "{second}");

    // A broken edit: restart refuses before stopping anything.
    let good = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, good.replace("[[tier]]", "[[tier]]\nbogus = 1")).unwrap();
    let bad = run(cmd("restart")).await;
    assert!(
        !bad.status.success() && said(&bad).contains("left alone"),
        "{}",
        said(&bad)
    );
    std::fs::write(&cfg, good).unwrap();
    let status = said(&run(cmd("status")).await);
    assert!(status.contains(&format!("process {}", pid())), "{status}");
}

#[tokio::test]
async fn start_fails_when_another_program_has_the_port_or_a_router_is_still_starting() {
    let up = fake(Mode::Hang, "local").await;
    let dir = TempDir::new();
    let cfg = config_file(&dir, &up.url);
    let cmd = || {
        vec![
            "start".into(),
            "--config".into(),
            cfg.clone().into_os_string(),
        ]
    };

    // A router `start` launched, still warming up (the upstream hangs), so its port is closed.
    let exe = env!("CARGO_BIN_EXE_slm-router");
    let mut warming = Command::new(exe)
        .args(["serve", "--warmup", "--config"])
        .arg(&cfg)
        .spawn()
        .unwrap();
    std::fs::write(dir.0.join("slm-router.pid"), warming.id().to_string()).unwrap();
    let second = run(cmd()).await;
    warming.kill().unwrap();
    warming.wait().unwrap();
    assert!(!second.status.success(), "{}", said(&second));
    assert!(
        said(&second).contains("still starting"),
        "{}",
        said(&second)
    );

    // Another program holds the port: nothing starts, and `start` says it failed.
    let text = std::fs::read_to_string(&cfg).unwrap();
    let bind = text.split('"').nth(1).unwrap().to_string();
    let _other = std::net::TcpListener::bind(&bind).unwrap();
    std::fs::remove_file(dir.0.join("slm-router.pid")).unwrap();
    let out = run(cmd()).await;
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("something else"), "{}", said(&out));
}
