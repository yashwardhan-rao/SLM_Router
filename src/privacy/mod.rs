//! Private content: a secret, personal data (opt-in), or one of `routing.private_cues`, anywhere
//! in a request. Such an auto-routed request is kept on local tiers (`routing::narrowed`).
//! Pure, no I/O.

mod decode;
mod keyed;
mod personal;
mod secret;
mod walk;

pub use personal::has_personal_data;
pub use secret::has_secret;
pub use walk::private_field;

use crate::{
    routing::{RoutingConfig, has_any_cue},
    schema::ChatRequest,
};
use serde_json::Value;

/// Whether any part of the request holds private content: messages, tool calls, tool definitions
/// and every other field, since all of them would reach the provider.
pub fn is_private(r: &ChatRequest, cfg: &RoutingConfig) -> bool {
    let private = |(k, v): (&String, &Value)| private_field(k, v, cfg);
    r.extra.iter().any(private)
        || (r.tools.iter()).any(|t| private_field("tools", t, cfg))
        || (r.response_format.iter()).any(|f| private_field("response_format", f, cfg))
        || (r.messages.iter())
            .any(|m| private_field("content", &m.content, cfg) || m.extra.iter().any(private))
}

/// Whether `log.prompts_path` keeps a request's last user message: not private, not empty, and
/// within `complex_prompt_tokens`. One rule for the router that saves and `ask`, which offers a
/// label only for a prompt that was saved.
pub fn prompt_kept(text: &str, private: bool, cfg: &RoutingConfig) -> bool {
    let too_long = crate::tokens::estimate(text) + 4 > cfg.complex_prompt_tokens;
    !private && !text.is_empty() && !too_long
}

pub fn private_text(text: &str, cfg: &RoutingConfig) -> bool {
    private_plain(text, cfg) || decode::decoded(text).is_some_and(|d| private_plain(&d, cfg))
}

fn private_plain(text: &str, cfg: &RoutingConfig) -> bool {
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
