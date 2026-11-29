//! `slm-router start`, `stop` and `status`: the router as a background process that holds no
//! window. `start` records the process id beside the config; `stop` checks it is still ours.

use crate::{ask, config::Config};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    let bind = cfg.server.bind.clone();
    if ask::reachable(&bind) {
        match our_pid(config) {
            Some(pid) => {
                println!("The router is already running at http://{bind} (process {pid}).")
            }
            None => {
                println!("Something is already answering at http://{bind}, so nothing was started.")
            }
        }
        return Ok(cfg);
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

/// One line on whether the router is running, and how it was started.
pub fn status(config: &Path) -> Result<String, String> {
    let bind = bind_of(config)?;
    Ok(match (ask::reachable(&bind), our_pid(config)) {
        (true, Some(pid)) => format!("Running in the background at http://{bind} (process {pid})."),
        (true, None) => format!(
            "Something is answering at http://{bind}: a router started in a window, or another program."
        ),
        (false, Some(pid)) => format!(
            "Starting: process {pid} runs, but http://{bind} does not answer yet. Its output is in {}",
            out_log(config).display()
        ),
        (false, None) => "Not running. Start it with: slm-router start".into(),
    })
}

fn tail(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(15)..].join("\n")
}

/// No console and a process group of its own, so closing this window or pressing Ctrl+C in it
/// leaves the router running.
fn detach(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        // A child inherits every inheritable handle, and this process's own stdio may be a
        // caller's pipe (a script reading `start`'s output). Held by the router, that pipe would
        // never close, and the caller would wait for the router's whole life. Unix needs none of
        // this: std marks its fds close-on-exec and replaces 0-2 in the child.
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        for h in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: plain calls on this process's own std handle. A missing handle makes
            // SetHandleInformation fail, which is harmless, and the flag does not change how this
            // process itself uses the handle.
            unsafe { SetHandleInformation(GetStdHandle(h), HANDLE_FLAG_INHERIT, 0) };
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
}

fn is_router(pid: u32) -> bool {
    let out = match cfg!(windows) {
        true => Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output(),
        false => Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .output(),
    };
    out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("slm-router"))
}

fn kill(pid: u32) -> Result<(), String> {
    // shortcut: on Windows this is a hard kill, so a request in flight is cut off and not logged;
    // a console-less process cannot be sent Ctrl+C. Add a shutdown signal if that ever matters.
    let out = match cfg!(windows) {
        true => Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .output(),
        false => Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output(),
    };
    match out {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "cannot stop process {pid}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("cannot stop process {pid}: {e}")),
    }
}
