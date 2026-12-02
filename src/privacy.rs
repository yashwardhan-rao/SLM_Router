//! Private content: a secret, or one of `routing.private_cues`, anywhere in a request. Such an
//! auto-routed request is kept on local tiers (`routing::narrowed`). Pure, no I/O.

use crate::{
    routing::{RoutingConfig, has_any_cue},
    schema::{ChatRequest, text_of},
};
use serde_json::Value;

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

/// Whether any message, or any tool call's arguments, holds a secret or a private cue.
pub fn is_private(r: &ChatRequest, cfg: &RoutingConfig) -> bool {
    r.messages.iter().any(|m| {
        let calls = m.extra.get("tool_calls").and_then(Value::as_array);
        let mut args = calls.into_iter().flatten();
        private_text(&text_of(&m.content), cfg)
            || args.any(|c| {
                c["function"]["arguments"]
                    .as_str()
                    .is_some_and(|a| private_text(a, cfg))
            })
    })
}

fn private_text(text: &str, cfg: &RoutingConfig) -> bool {
    // Cue matching lowercases a copy of the text, so it runs only when cues are configured.
    (cfg.detect_secrets && has_secret(text))
        || (!cfg.private_cues.is_empty() && has_any_cue(text, &cfg.private_cues))
}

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

/// `[export ]NAME=value` with an upper-case NAME holding a secret word, and a value of at least
/// 8 characters that is neither code nor a number: `API_KEY = os.getenv("API_KEY")`,
/// `TOKEN=${TOKEN}`, `API_KEY=<your key>` and `MAX_TOKENS=100000000` are not secrets. A quoted
/// value may hold spaces (a passphrase); `KEY` alone needs a value with letters and digits.
fn env_secret(line: &str) -> bool {
    let line = line.trim_start();
    let line = line.strip_prefix("export ").unwrap_or(line);
    let Some((name, value)) = line.split_once('=') else {
        return false;
    };
    let name = name.trim_end();
    let raw = value.trim().trim_end_matches([';', ',']);
    let value = raw.trim_matches(|c| c == '"' || c == '\'');
    let quoted = value.len() < raw.len();
    let upper = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_';
    let code = |c: char| (c.is_whitespace() && !quoted) || "()[]{}<>$`=".contains(c);
    let named = |words: &[&str]| name.split('_').any(|w| words.contains(&w));
    let random =
        value.bytes().any(|b| b.is_ascii_digit()) && value.bytes().any(|b| b.is_ascii_alphabetic());
    !name.is_empty()
        && name.bytes().all(upper)
        && (named(&SECRET_NAMES) || (named(&KEY_NAMES) && random))
        && value.len() >= 8
        && !value.contains(code)
        && !value.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        ] {
            assert!(!has_secret(s), "{s}");
        }
    }

    #[test]
    fn cues_and_tool_call_arguments_count() {
        let cfg = RoutingConfig {
            private_cues: vec!["project falcon".into()],
            ..Default::default()
        };
        let req = |messages| serde_json::from_value(json!({"model": "m", "messages": messages}));
        let cue = req(json!([{"role": "user", "content": "Status of Project-Falcon?"}]));
        assert!(is_private(&cue.unwrap(), &cfg));
        let call =
            json!({"function": {"name": "f", "arguments": "{\"k\":\"ghp_9aZx2Lq8Wm4Rt6Yv0Bn3\"}"}});
        let tool = req(json!([
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": null, "tool_calls": [call]}
        ]));
        assert!(is_private(&tool.unwrap(), &cfg));
        let off = RoutingConfig {
            detect_secrets: false,
            ..Default::default()
        };
        let key = req(json!([{"role": "user", "content": "sk-proj-4fT9xQ2mZ8bL1cV7nR3k"}]));
        assert!(!is_private(&key.unwrap(), &off));
    }
}
