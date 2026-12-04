//! Config checks: the shape every command needs, and the secrets only `serve` needs.

use super::Config;
use std::collections::HashSet;

/// The reasoning efforts OpenAI and Ollama accept.
const EFFORTS: [&str; 6] = ["none", "minimal", "low", "medium", "high", "xhigh"];

fn check_price(what: &str, p: Option<f64>) -> Result<(), String> {
    match p {
        Some(v) if !(v.is_finite() && v >= 0.0) => Err(format!("{what} must be a number >= 0")),
        _ => Ok(()),
    }
}

/// Shape checks every command needs, so `ladder()` never sees a half-written config.
pub(super) fn shape(cfg: &Config) -> Result<(), String> {
    let legacy = (cfg.local.is_some(), cfg.cloud.is_some());
    match (cfg.tier.is_empty(), legacy) {
        (true, (true, true)) | (false, (false, false)) => {}
        (false, _) => return Err("use [[tier]] entries or [local] + [cloud], not both".into()),
        (true, _) => {
            return Err("config needs [[tier]] entries, or both [local] and [cloud]".into());
        }
    }
    let t = cfg.routing.classifier_threshold;
    if !(t.is_finite() && t > 0.0) {
        return Err("routing.classifier_threshold must be > 0 (above 1 disables it)".into());
    }
    if cfg.server.max_inflight_body_bytes < cfg.server.max_body_bytes {
        return Err("server.max_inflight_body_bytes must be at least server.max_body_bytes".into());
    }
    if let Some(p) = cfg.pricing {
        if !cfg.tier.is_empty() {
            return Err("[pricing] is for [local] + [cloud]; set prices on each [[tier]]".into());
        }
        check_price("pricing.input_per_mtok", Some(p.input_per_mtok))?;
        check_price("pricing.output_per_mtok", Some(p.output_per_mtok))?;
    }
    let mut seen = HashSet::new();
    for t in &cfg.tier {
        let n = &t.name;
        if n.is_empty() || n == "auto" || !seen.insert(n.as_str()) {
            return Err(format!(
                "tier name {n:?} must be non-empty, unique and not \"auto\""
            ));
        }
        // `slm-router/local` must never reach a remote tier, nor `slm-router/cloud` a local one.
        if (n == "local" && !t.local) || (n == "cloud" && t.local) {
            return Err(format!(
                "tier {n:?}: a tier named \"local\" needs local = true, one named \"cloud\" local = false"
            ));
        }
        if t.input_per_mtok.is_some() != t.output_per_mtok.is_some() {
            return Err(format!(
                "tier {n:?}: set both input_per_mtok and output_per_mtok, or neither"
            ));
        }
        check_price(&format!("tier {n:?} input_per_mtok"), t.input_per_mtok)?;
        check_price(&format!("tier {n:?} output_per_mtok"), t.output_per_mtok)?;
        // Ollama ignores a value it does not know, so a typo would silently leave thinking on.
        if let Some(e) = &t.reasoning_effort
            && !EFFORTS.contains(&e.as_str())
        {
            return Err(format!(
                "tier {n:?}: reasoning_effort {e:?} must be one of {}",
                EFFORTS.join(", ")
            ));
        }
        if t.max_completion_tokens == Some(0) {
            return Err(format!("tier {n:?}: max_completion_tokens must be > 0"));
        }
    }
    for t in cfg.ladder() {
        if t.first_byte_timeout_ms == Some(0) || t.read_timeout_ms == Some(0) {
            return Err(format!(
                "tier {:?}: first_byte_timeout_ms and read_timeout_ms must be > 0",
                t.name
            ));
        }
    }
    Ok(())
}

impl Config {
    /// `serve` only: every `api_key_env` named in the config must be set, or that tier would be
    /// called without a key and its 401 relayed to clients, never failed over.
    pub fn check_secrets(&self) -> Result<(), String> {
        for t in self.ladder() {
            if let (Some(var), None) = (&t.api_key_env, &t.api_key) {
                return Err(format!(
                    "tier {:?}: environment variable {var} (api_key_env) is unset or empty; set it, \
                     or add a {var}=<key> line to the .env file next to the config",
                    t.name
                ));
            }
        }
        Ok(())
    }
}
