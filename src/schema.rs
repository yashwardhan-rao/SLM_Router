//! Typed view of an OpenAI chat request. Unknown fields ride along in `extra` so the proxy stays drop-in.

use crate::routing::{Features, Forced};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

mod needs;
use needs::needs;
pub use needs::stateful;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    #[serde(default)]
    pub content: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Text of a message: a plain string, or the `text` parts of a content array.
pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| {
                matches!(
                    p["type"].as_str(),
                    Some("text" | "input_text" | "output_text")
                )
            })
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn msg(role: &str, content: Value) -> Message {
    let extra = Map::new();
    Message {
        role: role.into(),
        content,
        extra,
    }
}

/// One `/v1/responses` input item as a chat message, for routing features only.
fn item_message(item: &Value) -> Option<Message> {
    if let Some(role) = item["role"].as_str() {
        let role = if role == "developer" { "system" } else { role };
        return Some(msg(role, item["content"].clone()));
    }
    match item["type"].as_str()? {
        "input_text" | "input_image" | "input_file" => {
            Some(msg("user", Value::Array(vec![item.clone()])))
        }
        "function_call" => Some(msg("assistant", item["arguments"].clone())),
        "function_call_output" => Some(msg("tool", item["output"].clone())),
        // reasoning, item_reference and unknown items carry no prompt text we can see.
        _ => None,
    }
}

/// The `/v1/responses` fields routing reads, type-checked. Unknown fields need no `extra` here:
/// the original body is what gets forwarded.
#[derive(Deserialize)]
struct ResponsesRequest {
    model: String,
    input: Option<Value>,
    instructions: Option<String>,
    stream: Option<bool>,
    tools: Option<Vec<Value>>,
    tool_choice: Option<Value>,
}

/// A chat-shaped view of a `/v1/responses` body so `features` and `session_id` apply unchanged.
pub fn responses_view(v: &Value) -> Result<ChatRequest, String> {
    let r = ResponsesRequest::deserialize(v).map_err(|e| e.to_string())?;
    let mut messages = Vec::new();
    if let Some(i) = r.instructions.filter(|s| !s.is_empty()) {
        messages.push(msg("system", i.into()));
    }
    match &r.input {
        Some(Value::String(s)) => messages.push(msg("user", s.as_str().into())),
        Some(Value::Array(items)) => messages.extend(items.iter().filter_map(item_message)),
        // A stored prompt can be the whole question.
        None | Some(Value::Null) if v["prompt"].is_object() => {}
        _ => return Err("`input` must be a string or an array of items".into()),
    }
    Ok(ChatRequest {
        model: r.model,
        messages,
        stream: r.stream,
        tools: r.tools.map(Value::Array),
        tool_choice: r.tool_choice,
        response_format: Some(v["text"]["format"].clone()).filter(|f| !f.is_null()),
        extra: Map::new(),
    })
}

/// The user messages before the last one, newest first, at most `n` of them.
pub fn earlier_user_texts(r: &ChatRequest, n: usize) -> Vec<String> {
    let users = r.messages.iter().rev().filter(|m| m.role == "user");
    users.skip(1).take(n).map(|m| text_of(&m.content)).collect()
}

pub fn features(r: &ChatRequest) -> Features {
    let forced = match r.model.as_str() {
        "slm-router/local" => Forced::Local,
        "slm-router/cloud" => Forced::Cloud,
        _ => Forced::Auto,
    };
    // +4 per message approximates the chat template's role and separator tokens.
    let est: usize = r
        .messages
        .iter()
        .map(|m| crate::tokens::estimate(&text_of(&m.content)) + 4)
        .sum();
    let last_user_text = r
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| text_of(&m.content));
    let (needs_tools, needs_vision) = needs(r);
    Features {
        forced,
        needs_capabilities: needs_tools || needs_vision,
        needs_tools,
        needs_vision,
        est_prompt_tokens: est,
        last_user_text: last_user_text.unwrap_or_default(),
        // Needs `routing.context_turns`: the handler sets it with `earlier_user_texts`.
        earlier_user_texts: Vec::new(),
        // Chat has no server-side state; `/v1/responses` sets this from `stateful`.
        requires_cloud: false,
        // Needs the config's cues: the handler sets it with `privacy::is_private`.
        private: false,
    }
}
