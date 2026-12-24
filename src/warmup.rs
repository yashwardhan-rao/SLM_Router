//! `serve --warmup`: load each local model before the first request, and warn when that cold load
//! outlasts the first-byte timeout that guards real requests.

use crate::{
    config::Config,
    upstream::{Api, client, post_json},
};
use serde_json::json;
use std::time::{Duration, Instant};

/// Best effort: a failed warm-up only means the first real request pays the cold load. Local tiers
/// warm in parallel, so one slow tier never holds up the others. Each is bounded by its read
/// timeout, not its first-byte timeout: paying the cold load is the whole point.
pub async fn warm_up(cfg: &Config) {
    let mut jobs = tokio::task::JoinSet::new();
    for t in cfg.ladder().into_iter().filter(|t| t.local) {
        jobs.spawn(async move {
            let body = json!({"model": t.model, "max_tokens": 1,
                "messages": [{"role": "user", "content": "hi"}]});
            let started = Instant::now();
            let key = t.api_key.as_deref();
            let wait = Some(t.read_timeout());
            let r = post_json(&client(&t), &t.base_url, Api::Chat, key, &body, wait).await;
            let took = started.elapsed();
            let secs = took.as_secs_f64();
            match r {
                Ok(reply) if reply.status == 404 => eprintln!(
                    "slm-router: warning: warm-up of {}: HTTP 404 from {}. Either the model {:?} is \
                     not there (run  ollama pull {} ) or base_url is not the /v1 endpoint",
                    t.name, t.base_url, t.model, t.model
                ),
                Ok(reply) if reply.status >= 400 => eprintln!(
                    "slm-router: warning: warm-up of {} answered with HTTP {} in {secs:.1} s",
                    t.name, reply.status
                ),
                Ok(reply) => eprintln!(
                    "slm-router: warm-up of {} answered with HTTP {} in {secs:.1} s",
                    t.name, reply.status
                ),
                Err(e) => eprintln!(
                    "slm-router: warning: warm-up of {} failed after {secs:.1} s: {}. Is it \
                     running at {}? Until it answers, its requests fail or go to another tier",
                    t.name, e.0, t.base_url
                ),
            }
            if let Some(w) = slow_load_warning(&t.name, took, t.first_byte_timeout()) {
                eprintln!("slm-router: warning: {w}");
            }
        });
    }
    jobs.join_all().await;
}

/// A warm-up slower than the tier's first-byte timeout means a cold request can never finish:
/// it times out mid-load, fails over, and Ollama abandons the load, so the next one starts over.
pub fn slow_load_warning(tier: &str, took: Duration, limit: Option<Duration>) -> Option<String> {
    let limit = limit.filter(|&l| took > l)?;
    Some(format!(
        "tier {tier:?} took {:.1} s to warm up, longer than its first_byte_timeout_ms ({} ms). \
         Once the model is unloaded (Ollama's keep-alive, 5 minutes by default), each cold request \
         will time out and fail over. Raise first_byte_timeout_ms above {} ms, or keep the model \
         loaded (OLLAMA_KEEP_ALIVE).",
        took.as_secs_f64(),
        limit.as_millis(),
        took.as_millis()
    ))
}

#[cfg(test)]
mod tests {
    use super::slow_load_warning;
    use std::time::Duration;

    #[test]
    fn warns_only_when_the_cold_load_outlasts_the_first_byte_timeout() {
        let s = Duration::from_secs;
        let w = slow_load_warning("local", s(19), Some(s(15))).unwrap();
        assert!(w.contains("19.0 s") && w.contains("above 19000 ms"), "{w}");
        assert_eq!(slow_load_warning("local", s(10), Some(s(15))), None);
        // A remote tier has no first-byte timeout, so nothing to warn about.
        assert_eq!(slow_load_warning("cloud", s(60), None), None);
    }
}
