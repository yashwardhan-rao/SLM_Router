//! Pure routing core: request features + policy + pin in, target + reason out. No I/O.

use serde::{Deserialize, Serialize};

mod classifier;
mod complexity;
mod context;
mod escalate;
mod features;
mod ladder;
#[cfg(test)]
mod tests;

pub use complexity::{AnswerCheck, RoutingConfig};
pub use escalate::escalation_target;
pub use ladder::{TierSpec, next_up};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Local,
    Cloud,
}

/// Effective policy after merging config default and the client header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Policy {
    #[default]
    Auto,
    LocalOnly,
    CloudOnly,
}

/// What the client's `model` field asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Forced {
    #[default]
    Auto,
    /// `slm-router/local`: the cheapest local tier.
    Local,
    /// `slm-router/cloud`: the cheapest non-local tier.
    Cloud,
    /// `slm-router/<tier name>`, resolved to its ladder index.
    Tier(usize),
}

/// Rule that decided the route; logged verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    LocalUnavailable,
    /// A non-local tier was unreachable, answered 5xx (or 429 with `failover_on_429`), and the
    /// request moved up the ladder.
    TierUnavailable,
    CircuitOpen,
    Forced,
    Policy,
    Stateful,
    Pinned,
    Capability,
    Context,
    Complexity,
    Classifier,
    Default,
    /// `answer_check = "escalate"` judged the local answer weak and a higher tier answered instead.
    /// `decide` never returns it.
    AnswerCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    /// Index into the ladder.
    pub tier: usize,
    /// Whether that tier is local; what the log's `target` field records.
    pub target: Target,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteError {
    /// Forced model contradicts the effective policy (HTTP 400).
    PolicyConflict,
    /// Prompt exceeds the context of every tier it may use (HTTP 400).
    ContextExceeded,
    /// Request depends on server-side state, but no tier it may use keeps it (HTTP 400).
    NeedsCloud,
    /// `slm-router/local` or `slm-router/cloud` with no such tier configured (HTTP 400).
    NoSuchTier,
}

impl RouteError {
    /// The OpenAI-style error code `serve` returns with the 400, and `route` prints.
    pub fn code(self) -> &'static str {
        match self {
            Self::PolicyConflict => "policy_conflict",
            Self::ContextExceeded => "context_length_exceeded",
            Self::NeedsCloud => "stateful_requires_cloud",
            Self::NoSuchTier => "model_not_found",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Features {
    pub forced: Forced,
    /// `needs_tools || needs_vision`. A caller that sets only this (as before 1.2.0) needs a tier
    /// with both.
    pub needs_capabilities: bool,
    /// Tools, tool_choice or a JSON-schema response_format present: needs `supports_tools`.
    pub needs_tools: bool,
    /// Images or files in a message: needs `supports_vision`.
    pub needs_vision: bool,
    pub est_prompt_tokens: usize,
    pub last_user_text: String,
    /// The user messages before the last one, newest first, as many as `context_turns` asks for.
    pub earlier_user_texts: Vec<String>,
    /// Stateful `/v1/responses` fields; a tier without `stateful` would silently drop them.
    pub requires_cloud: bool,
    /// A secret or a private cue somewhere in the request (`privacy::is_private`).
    pub private: bool,
}

/// The policy a request routes under: private content narrows `auto` to `local-only` on an
/// auto-routed request. A forced model, or a policy from config or header, is left as it is.
pub fn narrowed(policy: Policy, f: &Features) -> Policy {
    match (policy, f.forced) {
        (Policy::Auto, Forced::Auto) if f.private => Policy::LocalOnly,
        _ => policy,
    }
}

pub fn decide(
    f: &Features,
    cfg: &RoutingConfig,
    policy: Policy,
    pin: Option<usize>,
) -> Result<Decision, RouteError> {
    let policy = narrowed(policy, f);
    let specs = cfg.specs();
    let specs = &specs[..];
    let alias = |local: bool| specs.iter().position(|t| t.local == local);
    let forced = match f.forced {
        Forced::Auto => None,
        Forced::Local => Some(alias(true).ok_or(RouteError::NoSuchTier)?),
        Forced::Cloud => Some(alias(false).ok_or(RouteError::NoSuchTier)?),
        Forced::Tier(i) if i < specs.len() => Some(i),
        Forced::Tier(_) => return Err(RouteError::NoSuchTier),
    };
    if let Some(tier) = forced {
        return ladder::forced(specs, tier, f, policy);
    }
    let cands = ladder::allowed(specs, policy);
    let hard = context::rule5_turns(f, cfg);
    let auto = ladder::pick(specs, &cands, f, hard)?;
    if policy != Policy::Auto {
        // A policy that leaves one tier decided the route; with several, content still chooses.
        return Ok(match cands.len() {
            1 => ladder::dec(specs, auto.tier, Reason::Policy),
            _ => auto,
        });
    }
    // Rule 2: a pin sticks and only escalates. Below the pin, take the cheapest tier at or above
    // it that fits; if none can serve the request, the pin is ignored for this request.
    Ok(match pin {
        Some(p) if auto.tier < p => {
            let above: Vec<usize> = cands.into_iter().filter(|&i| i >= p).collect();
            ladder::pick(specs, &above, f, hard)
                .map_or(auto, |d| ladder::dec(specs, d.tier, Reason::Pinned))
        }
        Some(p) if auto.tier == p => ladder::dec(specs, p, Reason::Pinned),
        _ => auto,
    })
}

/// The Rule 5 classifier's probability for the last user message (with `context_turns`, the
/// highest over the messages rule 5 checks), logged so the threshold can be tuned on real traffic.
/// Same inputs as rule 5, so it is the score rule 5's classifier gives (or would give, when an
/// earlier rule, a cue, a pin or forcing decided). None for
/// prompts long enough that rule 5 never runs the classifier, which keeps a huge paste cheap.
pub fn classifier_score(f: &Features, cfg: &RoutingConfig) -> Option<f32> {
    if f.est_prompt_tokens > cfg.complex_prompt_tokens {
        return None;
    }
    let scores = context::turns(f, cfg).filter_map(|t| complexity::score_of(t, cfg));
    scores.reduce(f32::max)
}

/// Whether `text` holds any of `cues`, matched as rule 5 matches its cues.
pub fn has_any_cue(text: &str, cues: &[String]) -> bool {
    complexity::has_any(text, cues)
}

/// Whether rule 5's keyword cues alone would send this message to the cloud.
pub fn cued(text: &str, cfg: &RoutingConfig) -> bool {
    complexity::cued(text, cfg)
}
