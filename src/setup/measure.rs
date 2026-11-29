//! Measuring the chosen model on this machine: how long it takes to load, how much of it fits
//! in GPU memory, and how fast it answers.

use super::ollama::send;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How the model runs on this machine: one timed load and one timed short answer.
pub struct Measured {
    pub load: Duration,
    /// Share of the loaded model in GPU memory: 1.0 all of it, 0.0 none (CPU only).
    pub gpu_share: f64,
    pub tok_s: f64,
    /// The context Ollama gave the model, in tokens: the most one answer can use.
    pub context: u64,
}

/// Load `name` from scratch and time it, see how much of it sits in GPU memory, and time one
/// short answer.
pub async fn measure(c: &reqwest::Client, base: &str, name: &str) -> Result<Measured, String> {
    let generate = |body: Value| send(c.post(format!("{base}/api/generate")).json(&body));
    generate(json!({"model": name, "keep_alive": 0})).await?;
    let started = Instant::now();
    generate(json!({"model": name})).await?;
    let load = started.elapsed();

    let ps = send(c.get(format!("{base}/api/ps"))).await?;
    let m = (ps["models"].as_array().into_iter().flatten())
        .find(|m| m["name"] == name)
        .ok_or_else(|| format!("{name} was not loaded after loading it"))?;
    let (size, vram) = (
        m["size"].as_f64().unwrap_or(0.0),
        m["size_vram"].as_f64().unwrap_or(0.0),
    );
    let gpu_share = if size > 0.0 {
        (vram / size).min(1.0)
    } else {
        0.0
    };
    // Ollama's default when it does not report one.
    let context = m["context_length"].as_u64().unwrap_or(4096);

    // Thinking off: this times decoding, and thinking changes how many tokens an answer takes,
    // not how fast they come. `context` bounds that count.
    let prompt = "In about 80 words, explain why the sky is blue.";
    let body = json!({"model": name, "stream": false, "think": false, "options": {"num_predict": 128},
                      "messages": [{"role": "user", "content": prompt}]});
    let r = send(c.post(format!("{base}/api/chat")).json(&body)).await?;
    let (n, ns) = (
        r["eval_count"].as_f64().unwrap_or(0.0),
        r["eval_duration"].as_f64().unwrap_or(0.0),
    );
    if n == 0.0 || ns == 0.0 {
        return Err(format!("{name} gave no tokens to time"));
    }
    Ok(Measured {
        load,
        gpu_share,
        tok_s: n / (ns / 1e9),
        context,
    })
}
