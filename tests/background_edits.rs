//! A config edited while the background router runs must not strand that router.

mod common;
use common::*;
use std::process::{Command, Stdio};

#[tokio::test]
async fn a_running_router_survives_a_taken_port_and_stops_despite_a_broken_config() {
    let up = fake(Mode::Ok, "local").await;
    let dir = TempDir::new();
    let cfg = config_file(&dir, &up.url);
    let _stopper = Stopper(cfg.clone());
    let cmd = |c: &str| vec![c.into(), "--config".into(), cfg.clone().into_os_string()];
    let started = run(cmd("start")).await;
    assert!(started.status.success(), "{}", said(&started));
    let good = std::fs::read_to_string(&cfg).unwrap();
    let bind = good.split('"').nth(1).unwrap();

    // The new port belongs to another program: the router stays up where it was.
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = other.local_addr().unwrap().to_string();
    std::fs::write(&cfg, good.replace(bind, &taken)).unwrap();
    let r = run(cmd("restart")).await;
    assert!(
        !r.status.success() && said(&r).contains("left running"),
        "{}",
        said(&r)
    );

    std::fs::write(&cfg, "not toml [").unwrap();
    let status = said(&run(cmd("status")).await);
    assert!(
        status.contains("Running") && status.contains(bind),
        "{status}"
    );
    let stopped = said(&run(cmd("stop")).await);
    assert!(stopped.contains("Stopped the router"), "{stopped}");
    assert!(std::net::TcpListener::bind(bind).is_ok(), "port is free");
}

#[test]
fn output_into_a_closed_pipe_and_a_url_without_a_scheme_end_cleanly() {
    let dir = TempDir::new();
    let cfg = config_file(&dir, "http://127.0.0.1:9/v1");
    let exe = env!("CARGO_BIN_EXE_slm-router");
    for c in ["stats", "report"] {
        let mut p = Command::new(exe)
            .args([c, "--config"])
            .arg(&cfg)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(p.stdout.take()); // the reader goes away before anything is written
        let o = p.wait_with_output().unwrap();
        assert!(
            o.status.success() && o.stderr.is_empty(),
            "{c}: {}",
            said(&o)
        );
    }
    let o = Command::new(exe)
        .args(["ask", "--url", "127.0.0.1:8081", "hi"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(said(&o).contains("must start with http://"), "{}", said(&o));
}
