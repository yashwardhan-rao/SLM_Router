//! The file that records which process `start` launched, and on which address.

use super::os::is_router;
use std::path::{Path, PathBuf};

pub fn pid_file(config: &Path) -> PathBuf {
    config.with_file_name("slm-router.pid")
}

/// The recorded process id, if that process is still an slm-router (ids get reused), and the
/// address it was started on, which routers before 1.8.1 did not record.
pub fn running(config: &Path) -> Option<(u32, Option<String>)> {
    let text = std::fs::read_to_string(pid_file(config)).ok()?;
    let mut lines = text.lines();
    let pid: u32 = lines.next()?.trim().parse().ok()?;
    is_router(pid).then(|| (pid, lines.next().map(Into::into)))
}

pub fn our_pid(config: &Path) -> Option<u32> {
    running(config).map(|(pid, _)| pid)
}
