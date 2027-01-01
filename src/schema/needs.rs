//! What a request needs from the model that answers it.

use super::ChatRequest;
use serde_json::Value;

fn has_media(content: &Value) -> bool {
    content.as_array().is_some_and(|ps| {
        ps.iter().any(|p| {
            matches!(
                p["type"].as_str(),
                Some("image_url" | "input_image" | "input_file" | "file" | "input_audio")
            )
        })
    })
}

/// (tools, vision): tools, tool_choice, their older names `functions` and `function_call`, or a
/// JSON-schema response_format; images, files or audio, in or out.
pub(super) fn needs(r: &ChatRequest) -> (bool, bool) {
    let any = |v: Option<&Value>| v.and_then(Value::as_array).is_some_and(|t| !t.is_empty());
    let chosen = |v: Option<&Value>| v.is_some_and(|c| !c.is_null() && c != "none");
    let tools = any(r.tools.as_ref())
        || any(r.extra.get("functions"))
        || chosen(r.tool_choice.as_ref())
        || chosen(r.extra.get("function_call"));
    let schema = r
        .response_format
        .as_ref()
        .is_some_and(|f| f["type"] == "json_schema");
    let media = r.messages.iter().any(|m| has_media(&m.content))
        || r.extra.get("audio").is_some_and(Value::is_object);
    (tools || schema, media)
}

/// True when the request depends on state only the cloud keeps; Ollama ignores these silently.
/// SDKs send `null` / `false` defaults on stateless calls, so only set values count.
pub fn stateful(v: &Value) -> bool {
    let prev = v["previous_response_id"]
        .as_str()
        .is_some_and(|s| !s.is_empty());
    let conv = match &v["conversation"] {
        Value::String(s) => !s.is_empty(),
        c => c.is_object(),
    };
    let item_ref = v["input"]
        .as_array()
        .is_some_and(|items| items.iter().any(|i| i["type"] == "item_reference"));
    // A `prompt` names a template saved with the provider.
    let stored_prompt = v["prompt"].is_object();
    prev || conv || v["store"] == true || v["background"] == true || item_ref || stored_prompt
}

#[cfg(test)]
mod tests {
    use crate::schema::{features, responses_view, stateful};
    use serde_json::{Value, json};

    fn chat(key: &str, v: Value) -> (bool, bool) {
        let mut r = json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]});
        r[key] = v;
        let f = features(&serde_json::from_value(r).unwrap());
        (f.needs_tools, f.needs_vision)
    }

    #[test]
    fn old_function_fields_and_audio_need_a_capable_model() {
        assert_eq!(chat("functions", json!([{"name": "f"}])), (true, false));
        assert_eq!(chat("function_call", json!({"name": "f"})), (true, false));
        assert_eq!(chat("functions", json!([])), (false, false));
        assert_eq!(chat("function_call", json!("none")), (false, false));
        assert_eq!(chat("audio", json!({"voice": "x"})), (false, true));
        let part = json!([{"type": "input_audio", "input_audio": {"data": "", "format": "wav"}}]);
        let messages = json!([{"role": "user", "content": part}]);
        assert_eq!(chat("messages", messages), (false, true));
    }

    #[test]
    fn a_stored_prompt_is_stateful_and_needs_no_input() {
        let v = json!({"model": "m", "prompt": {"id": "pmpt_1"}});
        assert!(stateful(&v) && responses_view(&v).is_ok());
        let null = json!({"model": "m", "prompt": null});
        assert!(!stateful(&null) && responses_view(&null).is_err());
    }
}
