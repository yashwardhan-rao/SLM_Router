//! Secrets: provider API keys, PEM private keys and `NAME=value` secret lines.

/// Key prefixes of common providers (OpenAI and Anthropic, Stripe, Groq, GitHub, GitLab, Slack,
/// Hugging Face, AWS, Google, npm, PyPI).
const KEY_PREFIXES: [&str; 18] = [
    "sk-",
    "sk_live_",
    "rk_live_",
    "gsk_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "hf_",
    "AKIA",
    "AIza",
    "npm_",
    "pypi-",
    "ghr_",
];

/// `_`-separated words in an env-style name (`DB_PASSWORD=...`) that mark its value as a secret.
const SECRET_NAMES: [&str; 5] = ["SECRET", "TOKEN", "PASSWORD", "PASSWD", "PASS"];
/// Words that name a secret only when the value also looks random: `PRIMARY_KEY=customer_id`.
const KEY_NAMES: [&str; 2] = ["KEY", "APIKEY"];

/// A PEM or PGP private key, a provider key, a `NAME=value` line whose name says it is a secret,
/// or a token, URL password or `key: value` pair (`keyed.rs`).
pub fn has_secret(text: &str) -> bool {
    text.contains("PRIVATE KEY-----")
        || text.contains("PRIVATE KEY BLOCK-----")
        || has_key(text)
        || text.lines().any(env_secret)
        || super::keyed::has_token(text)
}

/// A known prefix followed by at least 16 key characters, one of them a digit. Real keys are
/// random, so the digit keeps long identifiers such as `hf_model_name_for_tests` out.
fn has_key(text: &str) -> bool {
    let key_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    text.split(|c: char| !key_char(c)).any(|tok| {
        KEY_PREFIXES.iter().any(|p| {
            tok.strip_prefix(p)
                .is_some_and(|t| t.len() >= 16 && t.bytes().any(|b| b.is_ascii_digit()))
        })
    })
}

/// `NAME=value` anywhere in the line, so also mid-sentence (`my config: AWS_SECRET_KEY=...`).
fn env_secret(line: &str) -> bool {
    // Measured once: re-trimming a long indent for every `=` would be quadratic.
    let indent = line.len() - line.trim_start().len();
    line.match_indices('=')
        .any(|(i, _)| assignment(&line[..i], &line[i + 1..], indent))
}

/// An upper-case NAME holding a secret word, then a value of at least 8 characters that is
/// neither code nor a number: `API_KEY = os.getenv("API_KEY")`, `TOKEN=${TOKEN}`,
/// `API_KEY=<your key>` and `MAX_TOKENS=100000000` are not secrets. An unquoted value ends at
/// whitespace, less base64 `=` padding; a quoted one may hold spaces (a passphrase) and `\"`.
/// `KEY` alone needs letters and digits, and so does any name that does not start the line
/// (after an optional `export`), so code such as `const TOKEN = process.env.TOKEN;` is not one.
fn assignment(before: &str, after: &str, indent: usize) -> bool {
    let before = before.trim_end();
    let upper = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    let start = before.trim_end_matches(upper).len();
    let (prefix, name) = before.split_at(start);
    let named = |words: &[&str]| name.split('_').any(|w| words.contains(&w));
    // `myPASS=` or `self.PASSWORD =`: part of a longer identifier, not an env-style name.
    let glued = prefix
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '.');
    if glued || (!named(&SECRET_NAMES) && !named(&KEY_NAMES)) {
        return false;
    }
    let line_start = matches!(prefix.get(indent..).unwrap_or("").trim_end(), "" | "export");
    let after = after.trim_start();
    // Every scan stops at the next `=` or unescaped closing quote, so many `=` stay linear.
    let value = match after.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let body = &after[1..];
            let mut escaped = false;
            let end = body.char_indices().find(|&(_, c)| {
                let close = !escaped && c == q;
                escaped = !escaped && c == '\\';
                close
            });
            &body[..end.map_or(body.len(), |(i, _)| i)]
        }
        _ => {
            let end = after
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(after.len());
            let pad = after[end..]
                .bytes()
                .take(3)
                .take_while(|&b| b == b'=')
                .count();
            let ends = after[end + pad..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
            if !(pad <= 2 && ends) {
                return false; // `A=B=C`: code, not a secret.
            }
            after[..end].trim_end_matches([';', ','])
        }
    };
    // A `$` inside a password is common; one in front makes it a shell variable.
    let code = |c: char| "()[]{}<>`=".contains(c);
    let random =
        value.bytes().any(|b| b.is_ascii_digit()) && value.bytes().any(|b| b.is_ascii_alphabetic());
    (random || (line_start && named(&SECRET_NAMES)))
        && value.len() >= 8
        && !value.contains(code)
        && !value.starts_with('$')
        && !value.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
#[path = "secret_tests.rs"]
mod tests;
