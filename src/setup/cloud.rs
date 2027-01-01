//! The optional cloud tier for hard questions: a preset or any OpenAI-compatible provider. The key
//! is checked with `GET {base}/models` and saved in the `.env` beside the config.

use super::{ask, keep::Kept, key, render::quote};
use std::io::{BufRead, Write};
use std::time::Duration;

/// The cloud model setup adds, and the key it saves for it.
pub struct Cloud {
    pub label: String,
    pub base_url: String,
    pub model: String,
    pub key_env: String,
    pub key: String,
    /// The tier's TOML lines after `api_key_env`: flags and prices.
    pub extra: String,
}

impl Cloud {
    /// Its `[[tier]]` in the config.
    pub fn tier(&self) -> String {
        format!(
            "[[tier]]\nname = \"cloud\"\nbase_url = {}\nmodel = {}\napi_key_env = {}\n{}",
            quote(&self.base_url),
            quote(&self.model),
            quote(&self.key_env),
            self.extra
        )
    }
}

pub enum Choice {
    /// Everything stays on this machine.
    Local,
    /// The cloud tiers of the config being replaced.
    Keep,
    New(Cloud),
}

struct Preset {
    label: &'static str,
    base_url: &'static str,
    model: &'static str,
    key_env: &'static str,
    about: &'static str,
    extra: &'static str,
}

/// Copied from the presets in `slm-router.example.toml`; prices as listed on 2026-12-29.
const PRESETS: [Preset; 2] = [
    Preset {
        label: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        model: "openai/gpt-oss-120b",
        key_env: "GROQ_API_KEY",
        about: "openai/gpt-oss-120b, fast, text only; $0.33 in, $0.71 out per million tokens",
        extra: "# Text only: it rejects images with a 400.\n\
                supports_tools = true\nsupports_vision = false\nhard = true\n\
                input_per_mtok = 0.33\noutput_per_mtok = 0.71\nprices_as_of = \"2026-12-29\"\n\
                # Groq cuts answers off at 3072 tokens (thinking included) unless asked for more.\n\
                max_completion_tokens = 16384\n",
    },
    Preset {
        label: "OpenAI",
        base_url: "https://api.openai.com/v1",
        model: "gpt-6.2-sol",
        key_env: "OPENAI_API_KEY",
        about: "gpt-6.2-sol, strongest; $2.00 in, $10.00 out per million tokens",
        extra: "# Chat Completions tool calls need /v1/responses on this model.\n\
                supports_tools = false\nstateful = true\nhard = true\n\
                input_per_mtok = 2.00\noutput_per_mtok = 10.00\nprices_as_of = \"2026-12-29\"\n",
    },
];

fn from_preset(p: &Preset) -> Cloud {
    let s = |s: &str| s.to_string();
    Cloud {
        label: s(p.label),
        base_url: s(p.base_url),
        model: s(p.model),
        key_env: s(p.key_env),
        key: String::new(),
        extra: s(p.extra),
    }
}

/// A prefixed name, so it cannot clash with another app's key in a shared `.env`.
const CUSTOM_KEY_ENV: &str = "SLM_ROUTER_CLOUD_KEY";

/// Offer a cloud model for hard questions. Enter, or ended input, changes nothing: it keeps the
/// cloud tiers there are, or stays all local.
pub async fn choose(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    hide_key: bool,
    kept: Option<&Kept>,
) -> Result<Choice, String> {
    let c = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("cannot start an HTTP client: {e}"))?;
    let custom = PRESETS.len() + 2;
    loop {
        say!(
            out,
            "\nHard questions can also go to a cloud model. That is optional."
        );
        say!(out, "  1) Skip: everything stays on this machine");
        for (i, p) in PRESETS.iter().enumerate() {
            say!(out, "  {}) {:<7} {}", i + 2, p.label, p.about);
        }
        say!(out, "  {custom}) Another OpenAI-compatible provider");
        let q = match kept {
            Some(k) => format!("Type a number, or press Enter to keep {}: ", k.models),
            None => "Type a number [1]: ".into(),
        };
        let a = ask(inp, out, &q)?.unwrap_or_default();
        let mut cloud = match a.parse::<usize>() {
            _ if a.is_empty() && kept.is_some() => return Ok(Choice::Keep),
            _ if a.is_empty() => return Ok(Choice::Local),
            Ok(1) => return Ok(Choice::Local),
            Ok(n) if (2..custom).contains(&n) => from_preset(&PRESETS[n - 2]),
            Ok(n) if n == custom => {
                let base = ask(inp, out, "Its base URL, ending in /v1: ")?.unwrap_or_default();
                let model = ask(inp, out, "The model to use: ")?.unwrap_or_default();
                if base.is_empty() || model.is_empty() {
                    continue;
                }
                if !base.starts_with("http://") && !base.starts_with("https://") {
                    say!(out, "The URL must start with http:// or https://.");
                    continue;
                }
                Cloud {
                    label: base.trim_end_matches('/').into(),
                    base_url: base.trim_end_matches('/').into(),
                    model,
                    key_env: CUSTOM_KEY_ENV.into(),
                    key: String::new(),
                    extra: "# Set either to false if this model takes no tools, or no images.\n\
                            supports_tools = true\nsupports_vision = true\nhard = true\n"
                        .into(),
                }
            }
            _ => {
                say!(out, "Type a number from 1 to {custom}.");
                continue;
            }
        };
        let Some(key) = key::read(inp, out, &c, &cloud, hide_key).await? else {
            continue;
        };
        if std::env::var(&cloud.key_env).is_ok_and(|v| !v.is_empty() && v != key) {
            say!(
                out,
                "\nImportant: {k} is also set in your environment, to a different key, and that \
                 one wins when the router starts. To use the key you just pasted, {}.\n",
                crate::dotenv::remove_hint(&cloud.key_env),
                k = cloud.key_env
            );
        }
        cloud.key = key;
        return Ok(Choice::New(cloud));
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
