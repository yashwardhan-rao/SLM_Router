//! Every string in a request's messages, including tool calls of any shape, checked for private
//! content. Walking the JSON, not known fields, keeps new item types from slipping past.

use super::private_text;
use crate::routing::RoutingConfig;
use serde_json::Value;

/// Fields of the API itself that hold ids, attachments or opaque blobs, not text a user wrote. An
/// image link may carry a signed token, which the provider needs to fetch it.
const OPAQUE: [&str; 11] = [
    "id",
    "call_id",
    "tool_call_id",
    "file_id",
    "data",
    "file_data",
    "file_url",
    "image_url",
    "encrypted_content",
    "signature",
    "thought_signature",
];

/// Fields of a remote MCP tool that hold the login the provider needs to call it.
const MCP_LOGIN: [&str; 3] = ["authorization", "headers", "server_url"];

/// Whether field `k` of a request or a message, with value `v`, holds private content.
pub fn private_field(k: &str, v: &Value, cfg: &RoutingConfig) -> bool {
    match (k, v) {
        ("model" | "tool_call_id", _) => false,
        ("tools", Value::Array(tools)) => tools.iter().any(|t| private_tool(t, cfg)),
        _ => walk(v, cfg, &OPAQUE),
    }
}

fn private_tool(t: &Value, cfg: &RoutingConfig) -> bool {
    match t.as_object() {
        Some(mcp) if t["type"] == "mcp" => {
            (mcp.iter()).any(|(k, v)| !MCP_LOGIN.contains(&k.as_str()) && walk(v, cfg, &OPAQUE))
        }
        _ => walk(t, cfg, &OPAQUE),
    }
}

fn walk(v: &Value, cfg: &RoutingConfig, skip: &[&str]) -> bool {
    match v {
        Value::String(s) => private_string(s, cfg),
        Value::Array(items) => items.iter().any(|i| walk(i, cfg, skip)),
        Value::Object(map) => map.iter().any(|(k, v)| {
            !skip.contains(&k.as_str()) && (walk(v, cfg, skip) || private_pair(k, v, cfg))
        }),
        _ => false,
    }
}

/// A structured `{"API_TOKEN": "..."}` is a secret only with its name beside it.
fn private_pair(k: &str, v: &Value, cfg: &RoutingConfig) -> bool {
    let short = v.as_str().filter(|s| s.len() <= 256 && !inline_file(s));
    short.is_some_and(|s| private_text(&format!("{k}={s}"), cfg))
}

/// `data:image/png;base64,...`: bytes, in which a cue or a key prefix is only a coincidence.
fn inline_file(s: &str) -> bool {
    s.starts_with("data:") && !s.contains(char::is_whitespace)
}

fn private_string(s: &str, cfg: &RoutingConfig) -> bool {
    if inline_file(s) {
        return false;
    }
    // Tool arguments and results are often JSON inside a string, where a newline is the two
    // characters `\n` and glues itself to the secret after it. So look at the decoded text too.
    // Its keys are the tool's own, so none is skipped: `data` may well hold a file's text.
    let json = s.trim_start().starts_with(['{', '[']);
    private_text(s, cfg)
        || (json && serde_json::from_str::<Value>(s).is_ok_and(|v| walk(&v, cfg, &[])))
}
