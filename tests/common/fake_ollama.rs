//! A fake Ollama native API for `setup`. Response shapes copied from Ollama 0.40.18 on 2026-11-29.

use super::spawn;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Ollama {
    /// `/api/tags` entries.
    pub models: Vec<Value>,
    /// Model name to (share in GPU memory, tokens/s).
    pub speed: Vec<(&'static str, f64, f64)>,
    pub loaded: Option<String>,
    /// Every `/api/generate` body, in order.
    pub generated: Vec<Value>,
}

pub type Shared = Arc<Mutex<Ollama>>;

/// An `/api/tags` entry as Ollama lists it.
pub fn tag(name: &str, size: u64, caps: &[&str]) -> Value {
    json!({"name": name, "model": name, "size": size,
           "details": {"format": "gguf", "parameter_size": "4.2B", "quantization_level": "Q4_K_M"},
           "capabilities": caps})
}

async fn tags(State(s): State<Shared>) -> Json<Value> {
    Json(json!({"models": s.lock().unwrap().models}))
}

async fn generate(State(s): State<Shared>, Json(b): Json<Value>) -> Json<Value> {
    let mut s = s.lock().unwrap();
    s.generated.push(b.clone());
    let reason = if b["keep_alive"] == 0 {
        "unload"
    } else {
        "load"
    };
    s.loaded = (reason == "load").then(|| b["model"].as_str().unwrap().to_string());
    Json(json!({"model": b["model"], "response": "", "done": true, "done_reason": reason}))
}

fn speed(s: &Ollama, name: &str) -> (f64, f64) {
    let found = s.speed.iter().find(|(n, ..)| *n == name);
    found.map_or((1.0, 220.0), |&(_, gpu, tps)| (gpu, tps))
}

async fn ps(State(s): State<Shared>) -> Json<Value> {
    let s = s.lock().unwrap();
    let models: Vec<Value> = (s.loaded.iter())
        .map(|n| {
            let size = 1_000_000_000_u64;
            let vram = (size as f64 * speed(&s, n).0) as u64;
            json!({"name": n, "model": n, "size": size, "size_vram": vram, "context_length": 4096})
        })
        .collect();
    Json(json!({"models": models}))
}

async fn chat(State(s): State<Shared>, Json(b): Json<Value>) -> Json<Value> {
    let tps = speed(&s.lock().unwrap(), b["model"].as_str().unwrap()).1;
    let ns = (87.0 / tps * 1e9) as u64;
    Json(
        json!({"model": b["model"], "message": {"role": "assistant", "content": "Because..."},
                "done": true, "eval_count": 87, "eval_duration": ns}),
    )
}

async fn pull(State(s): State<Shared>, Json(b): Json<Value>) -> String {
    let name = b["model"].as_str().unwrap();
    if name.starts_with("no-such") {
        return "{\"status\":\"pulling manifest\"}\n\
                {\"error\":\"pull model manifest: file does not exist\"}\n"
            .into();
    }
    s.lock()
        .unwrap()
        .models
        .push(tag(name, 1_321_098_329, &["completion", "tools"]));
    "{\"status\":\"pulling manifest\"}\n\
     {\"status\":\"pulling 74701a8c35f6\",\"digest\":\"sha256:74\",\"total\":100,\"completed\":40}\n\
     {\"status\":\"pulling 74701a8c35f6\",\"digest\":\"sha256:74\",\"total\":100,\"completed\":100}\n\
     {\"status\":\"success\"}\n"
        .into()
}

/// Its base URL (no `/v1`) and its state.
pub async fn fake_ollama(o: Ollama) -> (String, Shared) {
    let s: Shared = Arc::new(Mutex::new(o));
    let app = Router::new()
        .route(
            "/api/version",
            get(|| async { Json(json!({"version": "0.40.18"})) }),
        )
        .route("/api/tags", get(tags))
        .route("/api/generate", post(generate))
        .route("/api/ps", get(ps))
        .route("/api/chat", post(chat))
        .route("/api/pull", post(pull))
        .with_state(s.clone());
    (spawn(app).await, s)
}
