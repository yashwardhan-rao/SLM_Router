//! `slm-router init`: write the documented example config, never clobbering one by accident.

use std::path::Path;

/// The shipped example config, compiled in so `init` works from a bare binary.
pub const EXAMPLE: &str = include_str!("../slm-router.example.toml");

/// Write `EXAMPLE` to `path`; see `write_text`.
pub fn write(path: &Path, force: bool) -> Result<(), String> {
    write_text(path, EXAMPLE, force)
}

/// Write `text` to `path`. An existing file is an error unless `force`, and the directory must
/// already exist. The text goes to a temp file in the same directory first and is renamed into
/// place, so a crash or full disk never leaves a half-written config.
pub fn write_text(path: &Path, text: &str, force: bool) -> Result<(), String> {
    write_file(path, text, force, false)
}

/// `write_text` for a file of secrets: it replaces any old one, and on Unix it is owner-only
/// from the moment it is created.
pub fn write_secret(path: &Path, text: &str) -> Result<(), String> {
    write_file(path, text, true, true)
}

fn write_file(path: &Path, text: &str, force: bool, private: bool) -> Result<(), String> {
    let shown = path.display();
    // shortcut: exists-then-rename can race a concurrent writer, use a no-clobber link if init ever runs unattended.
    if path.exists() && !force {
        return Err(format!(
            "{shown} already exists; pass --force to overwrite it"
        ));
    }
    if path.is_dir() {
        return Err(format!("{shown} is a directory"));
    }
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !dir.is_dir() {
        return Err(format!("directory {} does not exist", dir.display()));
    }
    let name = path
        .file_name()
        .ok_or_else(|| format!("{shown} is not a file path"))?;
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    create(&tmp, private)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    // std's rename replaces an existing file on Windows too (MoveFileExW with REPLACE_EXISTING),
    // but Windows still refuses over a read-only target; with --force, remove it and retry once.
    let first = std::fs::rename(&tmp, path);
    let second = match first {
        Err(_) if force && path.is_file() => {
            std::fs::remove_file(path).and_then(|()| std::fs::rename(&tmp, path))
        }
        r => r,
    };
    second.map_err(|e| {
        if path.exists() {
            let _ = std::fs::remove_file(&tmp);
            format!("cannot write {shown}: {e}")
        } else {
            // The old file is gone; keep the new text where the user can find it.
            format!(
                "cannot write {shown}: {e}; the new text is in {}",
                tmp.display()
            )
        }
    })
}

/// A new temp file. A stale one is removed first, so a private file never inherits its mode.
fn create(tmp: &Path, private: bool) -> std::io::Result<std::fs::File> {
    let _ = std::fs::remove_file(tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private; // Windows: the user's AppData folder is already private to them.
    o.open(tmp)
}
