//! Starting the router at login: one small file where the desktop looks at login, running
//! `slm-router start`. Windows: a .cmd in the Startup folder. macOS: a LaunchAgent. Linux and
//! other Unix: an XDG autostart entry, which desktop sessions run; a server without a desktop
//! needs `contrib/slm-router.service` instead.

use std::path::{Path, PathBuf};

const LABEL: &str = "io.github.yashwardhan-rao.slm-router";

/// Where `os` runs things at login, found from its usual environment variables.
pub fn file(os: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    match os {
        "windows" => var("APPDATA").map(|d| {
            let startup = ["Microsoft", "Windows", "Start Menu", "Programs", "Startup"];
            startup
                .iter()
                .fold(d, |p, s| p.join(s))
                .join("slm-router.cmd")
        }),
        "macos" => var("HOME").map(|h| {
            h.join("Library/LaunchAgents")
                .join(format!("{LABEL}.plist"))
        }),
        _ => var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|d| d.join("autostart").join("slm-router.desktop")),
    }
}

/// This system's login file.
pub fn this_file() -> Option<PathBuf> {
    file(std::env::consts::OS, |k| std::env::var(k).ok())
}

/// The login file's text for `os`: run `exe start --config config`.
pub fn text(os: &str, exe: &Path, config: &Path) -> String {
    let (e, c) = (exe.display().to_string(), config.display().to_string());
    match os {
        // `start /min` gives `slm-router start` a minimised window, so login shows no console.
        // The file is UTF-8, but cmd.exe reads it in the OEM code page until `chcp 65001`, so a
        // path like C:\Users\José would not be found; a `%` in a path must be doubled.
        "windows" => format!(
            "@echo off\r\nchcp 65001 >nul\r\n\
             rem Written by slm-router: starts the router in the background at login.\r\n\
             rem To stop that, run  slm-router stop --at-login  or delete this file.\r\n\
             start \"\" /min \"{}\" start --config \"{}\"\r\n",
            e.replace('%', "%%"),
            c.replace('%', "%%")
        ),
        "macos" => format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\
             <key>Label</key><string>{LABEL}</string>\n<key>ProgramArguments</key>\n<array>\
             <string>{}</string><string>start</string><string>--config</string><string>{}</string></array>\n\
             <key>RunAtLoad</key><true/>\n<!-- start exits once the router runs; let the router outlive it. -->\n\
             <key>AbandonProcessGroup</key><true/>\n</dict>\n</plist>\n",
            xml(&e),
            xml(&c)
        ),
        _ => format!(
            "[Desktop Entry]\nType=Application\nName=SLM Router\n\
             Comment=Starts the router in the background at login. Undo: slm-router stop --at-login\n\
             Exec={} start --config {}\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
            exec_arg(&e),
            exec_arg(&c)
        ),
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// One `Exec=` argument, quoted and escaped as the desktop entry spec asks.
fn exec_arg(s: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    if s.chars().all(plain) {
        return s.to_string();
    }
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            // Escaped once for the quoting and once more for the string value.
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Write `file` so this program starts the router for `config` at login.
pub fn write(file: &Path, config: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let config = std::path::absolute(config).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let text = text(std::env::consts::OS, &exe, &config);
    std::fs::write(file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// Start at login from now on. Returns the file written.
pub fn enable(config: &Path) -> Result<PathBuf, String> {
    let f = this_file().ok_or("cannot find where this system starts programs at login")?;
    write(&f, config).map(|()| f)
}

/// Stop starting at login. Returns the file removed, if there was one.
pub fn disable() -> Result<Option<PathBuf>, String> {
    match this_file().filter(|f| f.exists()) {
        Some(f) => std::fs::remove_file(&f)
            .map(|()| Some(f.clone()))
            .map_err(|e| format!("cannot remove {}: {e}", f.display())),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(k: &str) -> Option<String> {
        let v = match k {
            "APPDATA" => r"C:\Users\a b\AppData\Roaming",
            "HOME" => "/home/a",
            _ => return None,
        };
        Some(v.into())
    }

    #[test]
    fn each_system_gets_its_own_login_file() {
        let w = file("windows", env).unwrap();
        assert!(
            w.ends_with("Start Menu/Programs/Startup/slm-router.cmd"),
            "{w:?}"
        );
        let m = file("macos", env).unwrap();
        assert_eq!(
            m,
            Path::new("/home/a/Library/LaunchAgents").join(format!("{LABEL}.plist"))
        );
        assert_eq!(
            file("linux", env).unwrap(),
            Path::new("/home/a/.config/autostart/slm-router.desktop")
        );
        let xdg = |k: &str| (k == "XDG_CONFIG_HOME").then(|| "/x".to_string());
        assert_eq!(
            file("linux", xdg).unwrap(),
            Path::new("/x/autostart/slm-router.desktop")
        );
        assert_eq!(file("windows", |_| None), None);
    }

    #[test]
    fn each_file_runs_start_with_this_config() {
        let (exe, cfg) = (
            Path::new("/o p/slm-router"),
            Path::new("/c/slm-router.toml"),
        );
        let w = text("windows", exe, cfg);
        assert!(
            w.contains(
                "start \"\" /min \"/o p/slm-router\" start --config \"/c/slm-router.toml\"\r\n"
            ),
            "{w}"
        );
        // Read as UTF-8 only after chcp; a `%` would otherwise expand as a variable.
        let w = text("windows", Path::new("C:/José 50%/slm-router.exe"), cfg);
        assert!(w.starts_with("@echo off\r\nchcp 65001 >nul\r\n"), "{w}");
        assert!(w.contains("\"C:/José 50%%/slm-router.exe\""), "{w}");
        let m = text("macos", Path::new("/a&b/slm-router"), cfg);
        assert!(
            m.contains("<string>/a&amp;b/slm-router</string><string>start</string>"),
            "{m}"
        );
        assert!(m.contains("<key>RunAtLoad</key><true/>"), "{m}");
        let l = text("linux", exe, cfg);
        assert!(
            l.contains("\nExec=\"/o p/slm-router\" start --config /c/slm-router.toml\n"),
            "{l}"
        );
        assert_eq!(exec_arg("/a$b\"c\\d%e"), "\"/a\\\\$b\\\\\"c\\\\\\\\d%%e\"");
    }
}
