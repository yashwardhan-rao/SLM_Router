//! Runs the real binary, for the tests of the background commands.

use super::TempDir;
use std::process::{Command, Output};

/// A config with one local tier at `upstream`, bound to a port nothing listens on.
pub fn config_file(dir: &TempDir, upstream: &str) -> std::path::PathBuf {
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
pub async fn run(args: Vec<std::ffi::OsString>) -> Output {
    let exe = env!("CARGO_BIN_EXE_slm-router");
    let run = move || Command::new(exe).args(args).output().unwrap();
    tokio::task::spawn_blocking(run).await.unwrap()
}

/// Stops the background router even when an assertion fails first.
pub struct Stopper(pub std::path::PathBuf);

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

pub fn said(o: &Output) -> String {
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    format!("{out}{err}")
}

/// The process id `start` recorded.
pub fn pid_of(dir: &TempDir) -> String {
    let text = std::fs::read_to_string(dir.0.join("slm-router.pid")).unwrap();
    text.lines().next().unwrap().to_string()
}
