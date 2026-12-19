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

/// A PEM private key, a provider key, or a `NAME=value` line whose name says it is a secret.
pub fn has_secret(text: &str) -> bool {
    text.contains("PRIVATE KEY-----") || has_key(text) || text.lines().any(env_secret)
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
    line.match_indices('=')
        .any(|(i, _)| assignment(&line[..i], &line[i + 1..]))
}

/// An upper-case NAME holding a secret word, then a value of at least 8 characters that is
/// neither code nor a number: `API_KEY = os.getenv("API_KEY")`, `TOKEN=${TOKEN}`,
/// `API_KEY=<your key>` and `MAX_TOKENS=100000000` are not secrets. An unquoted value ends at
/// whitespace; a quoted one may hold spaces (a passphrase). `KEY` alone needs letters and digits.
fn assignment(before: &str, after: &str) -> bool {
    let before = before.trim_end();
    let upper = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    let name = &before[before.trim_end_matches(upper).len()..];
    let named = |words: &[&str]| name.split('_').any(|w| words.contains(&w));
    if !named(&SECRET_NAMES) && !named(&KEY_NAMES) {
        return false;
    }
    let after = after.trim_start();
    // Every scan stops at the next `=` (or the closing quote), so a body of many `=` stays linear.
    let value = match after.chars().next() {
        Some(q @ ('"' | '\'')) => after[1..].split(q).next().unwrap_or(""),
        _ => {
            let end = after
                .find(|c: char| c.is_whitespace() || c == '=')
                .unwrap_or(after.len());
            if after[end..].starts_with('=') {
                return false; // `A=B=C` or `==`: code, not a secret.
            }
            after[..end].trim_end_matches([';', ','])
        }
    };
    let code = |c: char| "()[]{}<>$`=".contains(c);
    let random =
        value.bytes().any(|b| b.is_ascii_digit()) && value.bytes().any(|b| b.is_ascii_alphabetic());
    (named(&SECRET_NAMES) || (named(&KEY_NAMES) && random))
        && value.len() >= 8
        && !value.contains(code)
        && !value.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_found() {
        for s in [
            "my key is sk-proj-4fT9xQ2mZ8bL1cV7nR3k",
            "use gsk_8Hq2LmZ0pX4rT7vB1nC5yW3e please",
            "(AKIAIOSFODNN7EXAMPLE)",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk=\n",
            "export DB_PASSWORD='hunter2hunter2'",
            "  GROQ_API_KEY = abcdefgh12",
            "API_KEY = \"9f8e7d6c5b4a\";",
            "DB_PASSWORD=\"correct horse battery staple\"",
            "SLACK_BOT_TOKEN=abcdefghijklmnop",
            "analyze this config: AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "why does DB_PASSWORD=hunter2hunter2 fail to log in?",
            "GET /v1/x?API_KEY=9f8e7d6c5b4a1234",
        ] {
            assert!(has_secret(s), "{s}");
        }
    }

    #[test]
    fn ordinary_text_is_not_a_secret() {
        for s in [
            "what does sk-learn do?",
            "call hf_model_name_for_testing_purposes()",
            "set API_KEY=<your key> in the shell",
            "MAX_TOKENS=4096",
            "MAX_TOKENS=100000000",
            "API_KEY = os.getenv(\"API_KEY\")",
            "API_KEY = os.environ[\"API_KEY\"]",
            "export GITHUB_TOKEN=${GITHUB_TOKEN}",
            "if API_KEY == \"placeholder\":",
            "PRIMARY_KEY = \"customer_id\"",
            "CACHE_KEY=user_profile",
            "TOKENIZER_PATH=/models/tokenizer.json",
            "DB_PASSWORD=is required here",
            "risk-free sk-",
            "the public key is -----BEGIN PUBLIC KEY-----",
            "is it ok to write DB_PASSWORD=is required in the docs?",
            "a base64 tail like aGVsbG8gd29ybGQ= and b == c",
            "use MAX_TOKENS=4096 and TOKEN=${TOKEN} here",
        ] {
            assert!(!has_secret(s), "{s}");
        }
    }

    #[test]
    fn many_equals_signs_stay_fast() {
        // Each `=` used to scan to the end of the line: these took minutes.
        let t = std::time::Instant::now();
        assert!(!has_secret(&"=".repeat(1 << 20)));
        assert!(!has_secret(&"TOKEN=".repeat(200_000)));
        assert!(!has_secret(&"TOKEN= ".repeat(200_000)));
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
    }
}
