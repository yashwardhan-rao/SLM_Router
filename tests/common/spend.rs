//! The priced three-tier ladder and log rows the spend tests share.

use serde_json::json;
use slm_router::config::Config;

/// local, then `mid` and `top` with prices.
pub const TIERS: &str = r#"
[[tier]]
name = "local"
base_url = "http://127.0.0.1:1/v1"
model = "l"
local = true

[[tier]]
name = "mid"
base_url = "http://127.0.0.1:2/v1"
model = "m"
input_per_mtok = 1.0
output_per_mtok = 2.0

[[tier]]
name = "top"
base_url = "http://127.0.0.1:3/v1"
model = "t"
input_per_mtok = 3.0
output_per_mtok = 15.0
"#;

pub fn row(
    tier: Option<&str>,
    target: &str,
    tokens: (u64, u64),
    estimated: bool,
    outcome: &str,
) -> String {
    let mut r = json!({"v": 1, "ts": 10, "target": target, "failed_over": false,
        "prompt_tokens": tokens.0, "completion_tokens": tokens.1, "saved_usd": null,
        "total_ms": 5, "outcome": outcome, "tokens_estimated": estimated});
    if let Some(t) = tier {
        r["tier"] = json!(t);
    }
    r.to_string()
}

pub fn ladder() -> Vec<slm_router::config::TierCfg> {
    Config::from_toml(TIERS).unwrap().ladder()
}
