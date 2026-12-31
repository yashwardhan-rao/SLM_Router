//! Config checks: the shape every command needs, and the secrets only `serve` needs.

use super::Config;
use crate::routing::AnswerCheck;
use std::collections::HashSet;

/// The reasoning efforts OpenAI and Ollama accept.
const EFFORTS: [&str; 6] = ["none", "minimal", "low", "medium", "high", "xhigh"];

fn check_price(what: &str, p: Option<f64>) -> Result<(), String> {
    match p {
        Some(v) if !(v.is_finite() && v >= 0.0) => Err(format!("{what} must be a number >= 0")),
        _ => Ok(()),
    }
}

/// Days since 1970-01-01 of a real calendar date written `YYYY-MM-DD`; None for anything else.
pub(crate) fn days(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !(digits(0..4) && digits(5..7) && digits(8..10))
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| date[r].parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month = [
        31,
        28 + i64::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&m) || d < 1 || d > month[(m - 1) as usize] {
        return None;
    }
    // Days from civil (Howard Hinnant): count from 0000-03-01 so the leap day ends the year.
    let y = if m <= 2 { y - 1 } else { y };
    let (era, mp) = (y.div_euclid(400), (m + 9) % 12);
    let yoe = y - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5 + d - 1;
    Some(era * 146_097 + doe - 719_468)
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
    let threshold = cfg.routing.answer_check_threshold;
    if threshold.is_some_and(|t| !(t > 0.0 && t <= 1.0)) {
        return Err("routing.answer_check_threshold must be above 0 and at most 1".into());
    }
    if cfg.routing.answer_check == AnswerCheck::Escalate && threshold.is_none() {
        return Err(
            "routing.answer_check = \"escalate\" needs routing.answer_check_threshold, \
                    such as 0.8; there is no default"
                .into(),
        );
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
        let today = (crate::logging::now_ms() / 86_400_000) as i64;
        if let Some(d) = &t.prices_as_of
            && days(d).is_none_or(|d| d > today + 1)
        {
            return Err(format!(
                "tier {n:?}: prices_as_of {d:?} must be a past date like 2026-11-28"
            ));
        }
    }
    for t in cfg.ladder() {
        if !(t.base_url.starts_with("http://") || t.base_url.starts_with("https://")) {
            return Err(format!(
                "tier {:?}: base_url {:?} must start with http:// or https://",
                t.name, t.base_url
            ));
        }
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

#[cfg(test)]
mod tests {
    use super::days;

    #[test]
    fn dates_count_days_from_1970_and_reject_anything_else() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(days("1969-12-31"), Some(-1));
        assert_eq!(days("2000-03-01"), Some(11_017));
        assert_eq!(days("2026-12-18"), Some(20_805));
        assert!(days("2024-02-29").is_some());
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "26-12-18",
            "2026/12/18",
            "2026-1-18",
            "+026-12-18",
            "",
        ] {
            assert_eq!(days(bad), None, "{bad}");
        }
    }
}
