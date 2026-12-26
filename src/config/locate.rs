//! Which config file a command reads: `--config` or `ROUTER_CONFIG` as given, else
//! `./slm-router.toml`, else the one `slm-router setup` writes in the user config dir.

use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "slm-router.toml";

/// `%APPDATA%\slm-router` on Windows; `$XDG_CONFIG_HOME/slm-router` or `~/.config/slm-router`
/// elsewhere (macOS too, so one path works in every terminal).
pub fn user_dir(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    Some(base?.join("slm-router"))
}

/// The config path. `given` (from `--config` or `ROUTER_CONFIG`) is used as is, so a typo there
/// is reported as unreadable rather than silently falling back to another file.
pub fn locate(
    given: Option<&str>,
    user_dir: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Result<PathBuf, String> {
    // An empty `ROUTER_CONFIG` counts as unset, like every other empty variable.
    if let Some(p) = given.filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    let here = Path::new(FILE_NAME);
    if exists(here) {
        return Ok(here.into());
    }
    match user_dir.map(|d| d.join(FILE_NAME)) {
        Some(u) if exists(&u) => Ok(u),
        Some(u) => Err(format!(
            "no config found: {FILE_NAME} is not in this folder or at {}. \
             Run `slm-router setup` to create one",
            u.display()
        )),
        None => Err(format!(
            "no {FILE_NAME} in this folder. Run `slm-router setup` to create one"
        )),
    }
}

/// The user config file `setup` writes by default.
pub fn user_file() -> Option<PathBuf> {
    user_dir(|k| std::env::var(k).ok()).map(|d| d.join(FILE_NAME))
}

/// `locate` against the real environment and file system.
pub fn find(given: Option<&str>) -> Result<PathBuf, String> {
    let dir = user_dir(|k| std::env::var(k).ok());
    locate(given, dir.as_deref(), Path::is_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_beats_this_folder_which_beats_the_user_dir() {
        let user = Path::new("u");
        let all = |_: &Path| true;
        assert_eq!(
            locate(Some("x.toml"), Some(user), all).unwrap(),
            Path::new("x.toml")
        );
        assert_eq!(locate(None, Some(user), all).unwrap(), Path::new(FILE_NAME));
        assert_eq!(
            locate(Some(""), Some(user), all).unwrap(),
            Path::new(FILE_NAME)
        );
        let only_user = |p: &Path| p.starts_with("u");
        assert_eq!(
            locate(None, Some(user), only_user).unwrap(),
            user.join(FILE_NAME)
        );
        let none = |_: &Path| false;
        let e = locate(None, Some(user), none).unwrap_err();
        assert!(
            e.contains("slm-router setup")
                && e.contains(&user.join(FILE_NAME).display().to_string()),
            "{e}"
        );
        assert!(
            locate(None, None, none)
                .unwrap_err()
                .contains("slm-router setup")
        );
        // A given path is never second-guessed, even when it does not exist.
        assert_eq!(
            locate(Some("typo.toml"), Some(user), none).unwrap(),
            Path::new("typo.toml")
        );
    }

    #[test]
    fn user_dir_follows_each_platform_convention() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        let all = env(&[("APPDATA", "A"), ("XDG_CONFIG_HOME", "X"), ("HOME", "H")]);
        let home_only = env(&[("HOME", "H"), ("XDG_CONFIG_HOME", "")]);
        if cfg!(windows) {
            assert_eq!(user_dir(all), Some(Path::new("A").join("slm-router")));
            assert_eq!(user_dir(home_only), None);
        } else {
            assert_eq!(user_dir(all), Some(Path::new("X").join("slm-router")));
            assert_eq!(
                user_dir(home_only),
                Some(Path::new("H/.config/slm-router").into())
            );
        }
    }
}
