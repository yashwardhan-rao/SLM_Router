//! Tests for `render.rs`, kept apart so it stays under the 200-line rule.

use super::*;
use crate::config::Config;

fn measured(load_s: u64, tok_s: f64, gpu_share: f64) -> Measured {
    let load = Duration::from_secs(load_s);
    Measured {
        load,
        gpu_share,
        tok_s,
        context: 4096,
    }
}

#[test]
fn the_timeout_covers_a_doubled_load_and_a_full_context_answer() {
    // The 27B on a 16 GB card: a 19 s load at 12 tokens/s needs 38 s + 341 s.
    assert_eq!(first_byte_ms(Duration::from_secs(19), 4096, 12.0), 380_000);
    // A 1B at 220 tokens/s: 6 s + 18.6 s, rounded up to the next 5 s.
    assert_eq!(first_byte_ms(Duration::from_secs(3), 4096, 220.0), 25_000);
    assert_eq!(timeout_ms(&measured(0, 10_000.0, 1.0)), 15_000);
}

#[test]
fn a_rendered_config_loads_and_routes_to_the_measured_model() {
    let caps = |c: &[&str]| c.iter().map(|s| s.to_string()).collect();
    let m = measured(19, 12.0, 0.8);
    let log = Path::new(r"C:\Users\a b\AppData\Roaming\slm-router\slm-router.jsonl");
    for (have, tools, vision) in [
        (vec!["tools", "vision"], true, true),
        (vec!["tools"], true, false),
        (vec!["vision"], false, true),
        (vec!["thinking"], false, false),
        (vec![], false, false),
    ] {
        let model = Model {
            name: "qwen3.8:27b".into(),
            size: 1,
            params: String::new(),
            caps: caps(&have),
        };
        let text = render(
            "http://127.0.0.1:11434",
            &model,
            &m,
            None,
            "127.0.0.1:8081",
            log,
            have.is_empty(),
        );
        let cfg = Config::from_toml(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        cfg.validate().unwrap();
        assert_eq!(cfg.ladder().len(), 1);
        let t = &cfg.ladder()[0];
        // Alone, the local tier takes every prompt, however long.
        assert_eq!(t.max_context_tokens, None);
        assert_eq!(
            (t.model.as_str(), t.base_url.as_str()),
            ("qwen3.8:27b", "http://127.0.0.1:11434/v1")
        );
        let s = t.spec();
        assert_eq!(
            (t.local, s.supports_tools, s.supports_vision),
            (true, tools, vision)
        );
        let think = have.contains(&"thinking").then_some("none");
        assert_eq!(t.reasoning_effort.as_deref(), think);
        assert_eq!(
            (t.first_byte_timeout_ms, t.read_timeout_ms),
            (Some(380_000), Some(380_000))
        );
        assert_eq!(
            (cfg.server.bind.as_str(), cfg.log.path.as_str()),
            ("127.0.0.1:8081", log.to_str().unwrap())
        );
        // Saved only when setup's question was answered yes, here for the capability-less model.
        let saved = log.with_file_name("slm-router.prompts.jsonl");
        let want = have.is_empty().then(|| saved.to_str().unwrap());
        assert_eq!(cfg.log.prompts_path.as_deref(), want, "{text}");
    }
}
