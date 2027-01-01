//! Tests for `cloud.rs`, kept apart so it stays under the 200-line rule.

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
            Some(&c.tier()),
            "127.0.0.1:8080",
            Path::new("l"),
            false,
        );
        let cfg = crate::config::Config::from_toml(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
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
