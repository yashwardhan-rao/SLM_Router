//! Per-tier request defaults (`reasoning_effort`, `max_completion_tokens`): added to the body for
//! the tier being tried, in that API's form, only when the client set no value of its own.

use crate::{config::TierCfg, upstream::Api};
use serde_json::{Value, json};

/// Which defaults the client set itself, in any API's form; those are never touched.
#[derive(Clone, Copy)]
pub struct Own {
    effort: bool,
    limit: bool,
}

impl Own {
    pub fn of(body: &Value) -> Own {
        let has = |keys: &[&str]| keys.iter().any(|k| body.get(k).is_some());
        Own {
            effort: has(&["reasoning_effort", "reasoning"]),
            limit: has(&["max_tokens", "max_completion_tokens", "max_output_tokens"]),
        }
    }
}

/// Sets tier `t`'s defaults, or removes them for a tier without, so a failover never carries the
/// previous tier's (say "none", which Groq rejects) to the next one.
pub fn apply(body: &mut Value, api: Api, t: &TierCfg, own: Own) {
    let Some(o) = body.as_object_mut() else {
        return;
    };
    let mut put = |key: &str, v: Option<Value>| match v {
        Some(v) => drop(o.insert(key.into(), v)),
        None => drop(o.remove(key)),
    };
    let effort = t.reasoning_effort.as_deref();
    if !own.effort {
        match api {
            Api::Chat => put("reasoning_effort", effort.map(Value::from)),
            Api::Responses => put("reasoning", effort.map(|e| json!({ "effort": e }))),
        }
    }
    if !own.limit {
        let key = match api {
            Api::Chat => "max_completion_tokens",
            Api::Responses => "max_output_tokens",
        };
        put(key, t.max_completion_tokens.map(Value::from));
    }
}
