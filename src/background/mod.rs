//! `slm-router start`, `stop`, `restart` and `status`: the router as a background process that
//! holds no window. `start` records the process id beside the config; `stop` checks it is ours.

use crate::{ask, config::Config};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod os;
use os::{detach, is_router, kill};

fn pid_file(config: &Path) -> PathBuf {
    config.with_file_name("slm-router.pid")
}

/// The background router's own output (startup lines, warnings), beside the config.
pub fn out_log(config: &Path) -> PathBuf {
    config.with_file_name("slm-router.out.log")
}

/// The bind address, without the serve-only key checks.
fn bind_of(config: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(config)
        .map_err(|e| format!("cannot read {}: {e}", config.display()))?;
    Ok(Config::from_toml(&text)?.server.bind)
}

/// The recorded process id, if that process is still an slm-router; ids get reused.
fn our_pid(config: &Path) -> Option<u32> {
    let pid = std::fs::read_to_string(pid_file(config)).ok()?;
    let pid: u32 = pid.trim().parse().ok()?;
    is_router(pid).then_some(pid)
}

/// Start the router in the background, and return its config once it answers.
pub async fn start(config: &Path) -> Result<Config, String> {
    // Loaded here, in the user's window: a missing key or a stale variable must show up where
    // they can see it, not only in the background router's output file.
    let cfg = Config::load(config, None)?;
    for w in cfg.warnings() {
        eprintln!("slm-router: warning: {w}");
    }
    let bind = cfg.server.bind.clone();
    match (ask::reachable(&bind), our_pid(config)) {
        (true, Some(pid)) => {
            println!("The router is already running at http://{bind} (process {pid}).");
            return Ok(cfg);
        }
        (true, None) => {
            return Err(format!(
                "something else is already answering at http://{bind}, so nothing was started"
            ));
        }
        // `serve` warms up before it binds: a second router now would orphan the first.
        (false, Some(pid)) => {
            return Err(format!(
                "the router (process {pid}) is still starting; it loads the model first. Check \
                 with  slm-router status"
            ));
        }
        (false, None) => {}
    }
    let config = std::path::absolute(config).map_err(|e| e.to_string())?;
    let dir = config.parent().unwrap_or(Path::new("."));
    let log = out_log(&config);
    let out =
        std::fs::File::create(&log).map_err(|e| format!("cannot write {}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.args(["serve", "--warmup", "--config"]).arg(&config);
    // Its own folder, so it never pins the user's current folder (Windows cannot delete a
    // folder a process is working in).
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    detach(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start the router: {e}"))?;
    let pid = child.id();
    std::fs::write(pid_file(&config), pid.to_string()).map_err(|e| e.to_string())?;
    println!("Starting the router in the background; it loads the model first ...");
    let local = cfg
        .ladder()
        .into_iter()
        .filter(|t| t.local)
        .map(|t| t.read_timeout());
    let deadline = Instant::now() + Duration::from_secs(10) + local.max().unwrap_or_default();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            let _ = std::fs::remove_file(pid_file(&config));
            return Err(format!(
                "the router stopped while starting ({status}). It said:\n{}",
                tail(&log)
            ));
        }
        if ask::reachable(&bind) {
            println!(
                "Started: the router runs in the background at http://{bind}. Stop it with: slm-router stop"
            );
            // `serve` warms up before it binds, so its warm-up warnings are already in the log.
            // Config warnings were printed above, so they are not repeated.
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            for w in (text.lines()).filter(|l| l.contains("warning:") && l.contains("warm")) {
                println!("{w}");
            }
            return Ok(cfg);
        }
        if Instant::now() > deadline {
            return Err(format!(
                "the router (process {pid}) has not answered yet; see {}",
                log.display()
            ));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Stop the router `start` launched. Some(pid) when one was stopped, None when none was running.
pub async fn stop(config: &Path) -> Result<Option<u32>, String> {
    let bind = bind_of(config)?;
    let Some(pid) = our_pid(config) else {
        let _ = std::fs::remove_file(pid_file(config));
        if ask::reachable(&bind) {
            return Err(format!(
                "something is answering at http://{bind}, but `slm-router start` did not start it. \
                 If it is a router running in a window, press Ctrl+C there"
            ));
        }
        return Ok(None);
    };
    kill(pid)?;
    for _ in 0..40 {
        if !ask::reachable(&bind) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let _ = std::fs::remove_file(pid_file(config));
    Ok(Some(pid))
}

/// `stop`, then `start`, to pick up a changed config: the router has no hot reload. The config is
/// loaded first, so a broken edit leaves the running router alone.
pub async fn restart(config: &Path) -> Result<Config, String> {
    Config::load(config, None)
        .map_err(|e| format!("{e}\nThe running router, if any, was left alone"))?;
    match stop(config).await? {
        Some(pid) => println!("Stopped the router (process {pid})."),
        None => println!("The router was not running."),
    }
    start(config).await
}

/// One line on whether the router is running, and how it was started; false when nothing runs.
pub fn status(config: &Path) -> Result<(String, bool), String> {
    let bind = bind_of(config)?;
    let found = (ask::reachable(&bind), our_pid(config));
    let line = match found {
        (true, Some(pid)) => format!("Running in the background at http://{bind} (process {pid})."),
        (true, None) => format!(
            "Something is answering at http://{bind}: a router started in a window, or another program."
        ),
        (false, Some(pid)) => format!(
            "Starting: process {pid} runs, but http://{bind} does not answer yet. Its output is in {}",
            out_log(config).display()
        ),
        (false, None) => "Not running. Start it with: slm-router start".into(),
    };
    Ok((line, found != (false, None)))
}

fn tail(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}
