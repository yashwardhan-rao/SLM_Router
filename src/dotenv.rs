//! The `.env` file next to the config, where `setup` saves cloud keys so that no environment
//! variable has to be set by hand. `serve` reads it; a real environment variable always wins.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The `.env` beside the config at `config`.
pub fn path(config: &Path) -> PathBuf {
    config.with_file_name(".env")
}

/// `KEY=VALUE` pairs. Lenient, because the folder may hold another app's `.env`: a line that does
/// not parse is skipped, and only the keys a config names are ever looked up.
pub fn parse(text: &str) -> HashMap<String, String> {
    let pair = |l: &str| {
        let l = l.trim();
        let (k, v) = l.strip_prefix("export ").unwrap_or(l).split_once('=')?;
        let k = k.trim();
        // A `#` comment never has a plain key before its first `=`.
        let plain = !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        plain.then(|| (k.to_string(), unquote(v.trim()).to_string()))
    };
    // Windows PowerShell 5.1 starts a UTF-8 file with a byte order mark.
    let text = text.trim_start_matches('\u{feff}');
    text.lines().filter_map(pair).collect()
}

fn unquote(v: &str) -> &str {
    let inner = |q| v.strip_prefix(q)?.strip_suffix(q);
    inner('"').or_else(|| inner('\'')).unwrap_or(v)
}

/// The pairs in the `.env` beside `config`; none when there is no such file.
pub fn read(config: &Path) -> Result<HashMap<String, String>, String> {
    let p = path(config);
    match std::fs::read_to_string(&p) {
        Ok(t) => Ok(parse(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(e) => Err(format!("cannot read {}: {e}", p.display())),
    }
}

/// Secret lookup for `serve`: the environment first, then the `.env` beside `config`. An empty
/// variable counts as unset, as it does everywhere else. When both hold a key and they differ,
/// it warns: a stale variable left from an older setup silently beats the key setup just saved.
pub fn lookup(config: &Path) -> Result<impl Fn(&str) -> Option<String>, String> {
    let shown = path(config).display().to_string();
    read(config).map(|file| merge(file, shown))
}

fn merge(file: HashMap<String, String>, shown: String) -> impl Fn(&str) -> Option<String> {
    move |k| {
        let env = std::env::var(k).ok().filter(|v| !v.is_empty());
        match (env, file.get(k)) {
            (Some(e), Some(f)) if !f.is_empty() && e != *f => {
                eprintln!(
                    "slm-router: warning: {k} is set in your environment and in {shown}, to \
                     different keys. The environment one is used. If it is an old key, {}",
                    remove_hint(k)
                );
                Some(e)
            }
            (Some(e), _) => Some(e),
            (None, f) => f.cloned(),
        }
    }
}

/// How to remove a stale environment variable named `k`, for this platform.
pub fn remove_hint(k: &str) -> String {
    match cfg!(windows) {
        true => format!(
            "remove it with  [Environment]::SetEnvironmentVariable('{k}', $null, 'User')  \
             then open a new window"
        ),
        false => format!(
            "delete the line that sets {k} in your shell profile (e.g. ~/.bashrc), then open a \
             new terminal"
        ),
    }
}

/// Set `key` in the `.env` beside `config`, keeping every other line. Owner-only on Unix.
pub fn set(config: &Path, key: &str, value: &str) -> Result<(), String> {
    let p = path(config);
    let old = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", p.display())),
    };
    let keep = |l: &&str| !parse(l).contains_key(key);
    let mut text: String = old.lines().filter(keep).map(|l| format!("{l}\n")).collect();
    text.push_str(&format!("{key}={value}\n"));
    crate::init::write_secret(&p, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing_skips_what_it_cannot_read_and_strips_quotes_and_export() {
        assert_eq!(parse("\u{feff}A=1")["A"], "1", "a byte order mark");
        let text = "# a comment\r\nA=1\r\n\nexport B = \"two words\"\nC='x'\nnot a pair\n\
                    D=\"\nweird key=3\n#E=4\nF=a=b\n";
        let got = parse(text);
        let want = [
            ("A", "1"),
            ("B", "two words"),
            ("C", "x"),
            ("D", "\""),
            ("F", "a=b"),
        ];
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (k, v) in want {
            assert_eq!(got.get(k).map(String::as_str), Some(v), "{k}");
        }
    }

    #[test]
    fn a_real_environment_variable_wins_over_the_file() {
        // PATH is always set; the other name never is.
        let file = parse("PATH=from-file\nSLM_ROUTER_TEST_NEVER_SET=from-file\n");
        let get = merge(file, ".env".into());
        assert_ne!(get("PATH").as_deref(), Some("from-file"));
        assert_eq!(
            get("SLM_ROUTER_TEST_NEVER_SET").as_deref(),
            Some("from-file")
        );
        assert_eq!(get("SLM_ROUTER_TEST_ALSO_NEVER_SET"), None);
    }
}
