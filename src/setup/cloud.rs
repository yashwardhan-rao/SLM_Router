//! The optional cloud tier for hard questions: a preset or any OpenAI-compatible provider. The key
//! is checked with `GET {base}/models` and saved in the `.env` beside the config.

use super::{ask, key};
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

/// Offer a cloud model for hard questions. None, also when the input ends, keeps all local.
pub async fn choose(
    inp: &mut impl BufRead,
    out: &mut impl Write,
    hide_key: bool,
) -> Result<Option<Cloud>, String> {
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
        let Some(a) = ask(inp, out, "Type a number [1]: ")? else {
            return Ok(None);
        };
        let mut cloud = match a.parse::<usize>() {
            _ if a.is_empty() => return Ok(None),
            Ok(1) => return Ok(None),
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
        return Ok(Some(cloud));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{measure::Measured, ollama::Model, render::render};
    use super::*;
    use std::path::Path;

    #[test]
    fn the_presets_match_the_example_config() {
        for p in PRESETS {
            for s in [p.base_url, p.model, p.key_env] {
                assert!(
                    crate::init::EXAMPLE.contains(s),
                    "{s} is not in the example config"
                );
            }
        }
    }

    #[test]
    fn each_preset_renders_a_two_tier_config_that_loads() {
        let m = Measured {
            load: Duration::from_secs(1),
            gpu_share: 1.0,
            tok_s: 100.0,
            context: 8192,
        };
        let model = Model {
            name: "llama3.2:1b".into(),
            size: 1,
            params: String::new(),
            caps: vec![],
        };
        for p in &PRESETS {
            let c = from_preset(p);
            let text = render(
                "http://o",
                &model,
                &m,
                Some(&c),
                "127.0.0.1:8080",
                Path::new("l"),
                false,
            );
            let cfg =
                crate::config::Config::from_toml(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            cfg.validate().unwrap();
            let l = cfg.ladder();
            assert_eq!(l.len(), 2, "{text}");
            // Prompts longer than the local context now move up instead of being cut.
            assert_eq!(l[0].max_context_tokens, Some(8192));
            let t = &l[1];
            assert_eq!((t.name.as_str(), t.local, t.hard), ("cloud", false, true));
            assert_eq!(t.api_key_env.as_deref(), Some(p.key_env));
            assert!(t.pricing().is_some() && t.prices_as_of.is_some(), "{text}");
            // Without it, Groq cuts answers off at 3072 tokens.
            let limit = (p.label == "Groq").then_some(16384);
            assert_eq!(t.max_completion_tokens, limit, "{text}");
        }
    }
}
