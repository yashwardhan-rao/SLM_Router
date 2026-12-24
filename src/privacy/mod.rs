//! Private content: a secret, personal data (opt-in), or one of `routing.private_cues`, anywhere
//! in a request. Such an auto-routed request is kept on local tiers (`routing::narrowed`).
//! Pure, no I/O.

mod keyed;
mod personal;
mod secret;

pub use personal::has_personal_data;
pub use secret::has_secret;

use crate::{
    routing::{RoutingConfig, has_any_cue},
    schema::{ChatRequest, text_of},
};
use serde_json::Value;

/// Whether any message, or any tool call's arguments, holds private content.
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

/// Whether `log.prompts_path` keeps a request's last user message: not private, not empty, and
/// within `complex_prompt_tokens`. One rule for the router that saves and `ask`, which offers a
/// label only for a prompt that was saved.
pub fn prompt_kept(text: &str, private: bool, cfg: &RoutingConfig) -> bool {
    let too_long = crate::tokens::estimate(text) + 4 > cfg.complex_prompt_tokens;
    !private && !text.is_empty() && !too_long
}

pub fn private_text(text: &str, cfg: &RoutingConfig) -> bool {
    // Cue matching lowercases a copy of the text, so it runs only when cues are configured.
    (cfg.detect_secrets && has_secret(text))
        || (cfg.detect_personal_data && has_personal_data(text))
        || (!cfg.private_cues.is_empty() && has_any_cue(text, &cfg.private_cues))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        let email = || req(json!([{"role": "user", "content": "write to priya@gmail.com"}]));
        assert!(
            !is_private(&email().unwrap(), &cfg),
            "personal data is opt-in"
        );
        let on = RoutingConfig {
            detect_personal_data: true,
            ..Default::default()
        };
        assert!(is_private(&email().unwrap(), &on));
    }
}
