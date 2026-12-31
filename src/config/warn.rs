//! Settings that parse but likely do not do what was meant.

use super::{Config, TierCfg};
use crate::routing::{AnswerCheck, Policy};

impl Config {
    /// Settings that parse but likely do not do what was meant. Printed at startup, never fatal.
    pub fn warnings(&self) -> Vec<String> {
        let mut out: Vec<String> = self.escalation_warning().into_iter().collect();
        if self.tier.is_empty() {
            return out;
        }
        // shortcut: a key set to its default value is not caught; serde cannot tell us it was set.
        let d = crate::routing::RoutingConfig::default();
        if self.routing.local_supports_tools != d.local_supports_tools
            || self.routing.local_max_context_tokens != d.local_max_context_tokens
        {
            out.push(
                "[routing] local_supports_tools / local_max_context_tokens are ignored with \
                 [[tier]]; set supports_tools / max_context_tokens on each tier"
                    .into(),
            );
        }
        let Some(top) = self.tier.last().and_then(TierCfg::pricing) else {
            return out;
        };
        for t in &self.tier[..self.tier.len() - 1] {
            if let Some(p) = t.pricing()
                && (p.input_per_mtok > top.input_per_mtok
                    || p.output_per_mtok > top.output_per_mtok)
            {
                out.push(format!(
                    "tier {:?} is priced above the top tier; its saved_usd will be negative",
                    t.name
                ));
            }
        }
        out
    }

    /// `answer_check = "escalate"` in a config where no answer can ever move up.
    fn escalation_warning(&self) -> Option<String> {
        if self.routing.answer_check != AnswerCheck::Escalate {
            return None;
        }
        let why = if self.server.policy != Policy::Auto {
            "server.policy is not \"auto\""
        } else {
            let ladder = self.ladder();
            let below_top = ladder.len().saturating_sub(1);
            if ladder[..below_top].iter().any(|t| t.local) {
                return None;
            }
            "no local tier has a tier above it"
        };
        Some(format!(
            "routing.answer_check = \"escalate\" never escalates here: {why}"
        ))
    }
}
