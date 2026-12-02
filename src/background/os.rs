//! The OS side of the background router: detach it from this window, check that a process id
//! is still an slm-router, and stop it.

use std::process::Command;

/// No console and a process group of its own, so closing this window or pressing Ctrl+C in it
/// leaves the router running.
pub fn detach(cmd: &mut Command) {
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

pub fn is_router(pid: u32) -> bool {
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

pub fn kill(pid: u32) -> Result<(), String> {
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
