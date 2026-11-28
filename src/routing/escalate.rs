//! Escalation (design stage, not wired in): does a local tier's non-streamed answer look too weak
//! to return, so the request should be retried one tier up? Pure: reply JSON in, verdict out.
//! See docs/escalation.md for what is still undecided before this reaches the request path.

use serde_json::Value;

/// Why an answer counts as weak. Each variant is one cheap, explainable signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weak {
    /// No text and no tool call.
    Empty,
    /// The model declined or said it could not do the task.
    Refusal,
    /// The model said it does not know or is unsure.
    Unsure,
}

/// Openings that mean "I won't / can't", matched case-insensitively at the start of the answer
/// only, so an answer that merely quotes such a phrase later is not flagged.
const REFUSALS: &[&str] = &[
    "i can't",
    "i cannot",
    "i'm unable",
    "i am unable",
    "i'm not able",
    "i am not able",
    "sorry, i can't",
    "i'm sorry, but i can't",
    "i'm sorry, but i cannot",
    "as an ai",
];

const UNSURE: &[&str] = &[
    "i don't know",
    "i do not know",
    "i'm not sure",
    "i am not sure",
];

/// The verdict for a chat completion or `/v1/responses` body. A tool call is never weak: the
/// client acts on it, not on its prose. A reply cut off by `max_tokens` is not weak either,
/// because the client chose the limit.
pub fn weak_answer(reply: &Value) -> Option<Weak> {
    let (text, tool_call) = answer(reply);
    if tool_call {
        return None;
    }
    let t = text.trim_start().to_lowercase().replace('\u{2019}', "'");
    if t.trim().is_empty() {
        return Some(Weak::Empty);
    }
    if REFUSALS.iter().any(|p| t.starts_with(p)) {
        return Some(Weak::Refusal);
    }
    if UNSURE.iter().any(|p| t.starts_with(p)) {
        return Some(Weak::Unsure);
    }
    None
}

/// (answer text, whether it called a tool), for either API shape.
fn answer(reply: &Value) -> (String, bool) {
    if let Some(msg) = reply["choices"].get(0).map(|c| &c["message"]) {
        let tools = msg["tool_calls"].as_array().is_some_and(|a| !a.is_empty());
        return (
            msg["content"].as_str().unwrap_or_default().to_owned(),
            tools,
        );
    }
    let mut text = String::new();
    let mut tools = false;
    for item in reply["output"].as_array().into_iter().flatten() {
        tools |= item["type"] == "function_call";
        for part in item["content"].as_array().into_iter().flatten() {
            text.push_str(part["text"].as_str().unwrap_or_default());
        }
    }
    (text, tools)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat(content: &str) -> Value {
        json!({"choices": [{"message": {"role": "assistant", "content": content}}]})
    }

    #[test]
    fn chat_answers_are_judged_by_their_opening() {
        assert_eq!(weak_answer(&chat("Paris.")), None);
        assert_eq!(weak_answer(&chat("  ")), Some(Weak::Empty));
        assert_eq!(
            weak_answer(&chat("I can\u{2019}t help with that.")),
            Some(Weak::Refusal)
        );
        assert_eq!(
            weak_answer(&chat("As an AI, I have no opinions.")),
            Some(Weak::Refusal)
        );
        assert_eq!(
            weak_answer(&chat("I'm not sure, but maybe 42.")),
            Some(Weak::Unsure)
        );
        // Quoting a refusal later is not one.
        assert_eq!(weak_answer(&chat("He said \"I can't\" and left.")), None);
    }

    #[test]
    fn a_tool_call_is_never_weak_even_without_text() {
        let r = json!({"choices": [{"message": {"content": null,
            "tool_calls": [{"id": "c", "type": "function", "function": {"name": "f", "arguments": "{}"}}]}}]});
        assert_eq!(weak_answer(&r), None);
        let r = json!({"output": [{"type": "function_call", "name": "f", "arguments": "{}"}]});
        assert_eq!(weak_answer(&r), None);
    }

    #[test]
    fn responses_answers_join_their_text_parts() {
        let r = json!({"output": [{"type": "message", "content": [
            {"type": "output_text", "text": "I don't "}, {"type": "output_text", "text": "know."}]}]});
        assert_eq!(weak_answer(&r), Some(Weak::Unsure));
        let r = json!({"output": [{"type": "message", "content": [{"type": "output_text", "text": "4"}]}]});
        assert_eq!(weak_answer(&r), None);
        assert_eq!(weak_answer(&json!({"output": []})), Some(Weak::Empty));
    }
}
