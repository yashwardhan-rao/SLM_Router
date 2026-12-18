//! Measured cloud spend: the token counts the cloud itself reported, as the log holds them,
//! priced with the config's current prices. A reasoning model's hidden reasoning is in those
//! counts (OpenAI-compatible `completion_tokens` includes it), unlike in `saved_usd`.

use super::Summary;
use crate::config::TierCfg;
use serde::Serialize;

/// Measured spend, in `report --json` beside `saved_usd` (since v1.3.0). Zero and null until
/// `Summary::priced` fills it in.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Spend {
    /// Cloud rows' own token counts at the config's prices. Null when none could be priced.
    pub spent_usd: Option<f64>,
    pub spent_requests: usize,
    /// Of `spent_requests`, rows whose token counts the router estimated.
    pub spent_estimated: usize,
    /// Cloud rows on a tier the config does not price.
    pub spent_unpriced: usize,
}

/// The cloud rows of one tier, summed. Cost is linear in tokens, so pricing the sums is exact.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TierTokens {
    pub tier: String,
    pub requests: usize,
    pub prompt: u64,
    pub completion: u64,
    /// Rows whose counts are the router's estimate, because the cloud reported none.
    pub estimated: usize,
}

/// Adds one cloud row to its tier's sums.
pub(super) fn tally(sums: &mut Vec<TierTokens>, tier: &str, tokens: (u64, u64), estimated: bool) {
    let i = match sums.iter().position(|t| t.tier == tier) {
        Some(i) => i,
        None => {
            sums.push(TierTokens {
                tier: tier.to_string(),
                ..Default::default()
            });
            sums.len() - 1
        }
    };
    let t = &mut sums[i];
    t.requests += 1;
    t.prompt = t.prompt.saturating_add(tokens.0);
    t.completion = t.completion.saturating_add(tokens.1);
    t.estimated += usize::from(estimated);
}

impl Summary {
    /// Prices the cloud rows with `ladder`, the current config's tiers. The log keeps no prices,
    /// so a price changed since applies to old rows too; a tier with no price, or one no longer in
    /// the config, is counted in `spent_unpriced` rather than charged as zero.
    pub fn priced(mut self, ladder: &[TierCfg]) -> Summary {
        let (mut usd, mut n, mut est, mut unpriced) = (0.0, 0, 0, 0);
        for t in &self.cloud_tokens {
            let tier = ladder.iter().find(|c| c.name == t.tier);
            let Some(cost) = tier.and_then(|c| c.cost(t.prompt, t.completion)) else {
                unpriced += t.requests;
                continue;
            };
            usd += cost;
            (n, est) = (n + t.requests, est + t.estimated);
        }
        self.spend = Spend {
            spent_usd: (n > 0).then_some(usd),
            spent_requests: n,
            spent_estimated: est,
            spent_unpriced: unpriced,
        };
        self
    }
}

/// The `stats` line: the figure, then what it rests on.
pub fn line(s: &Summary) -> String {
    let (cloud, s) = (s.cloud, &s.spend);
    let Some(usd) = s.spent_usd else {
        return match (cloud, s.spent_unpriced) {
            (0, _) => "cloud spend: n/a (no cloud requests)".into(),
            (_, 0) => "cloud spend: n/a (not priced)".into(),
            (_, u) => format!("cloud spend: n/a ({u} on a tier with no price)"),
        };
    };
    let mut parts = vec![format!(
        "{} requests at the config's current prices",
        s.spent_requests
    )];
    if s.spent_estimated > 0 {
        parts.push(format!("{} with estimated tokens", s.spent_estimated));
    }
    if s.spent_unpriced > 0 {
        parts.push(format!("{} on a tier with no price", s.spent_unpriced));
    }
    format!("cloud spend: ${usd:.6} ({})", parts.join("; "))
}
