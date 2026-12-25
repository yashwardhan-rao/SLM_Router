//! A router with `answer_check = "log"` over one fake model that also answers check requests.

use super::{TempDir, config, serve, spawn};
use axum::{Json, Router, extract::State, response::IntoResponse, routing::post};
use serde_json::{Value, json};
use slm_router::{config::Config, routing::AnswerCheck};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How the fake model treats a check request, and how it ends its answers.
#[derive(Clone, Copy)]
pub struct Model {
    pub check_ms: u64,
    pub check_status: u16,
    pub finish: &'static str,
}

pub const GOOD: Model = Model {
    check_ms: 0,
    check_status: 200,
    finish: "stop",
};

pub type Seen = Arc<Mutex<Vec<Value>>>;

async fn handle(
    State((m, seen)): State<(Model, Seen)>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    seen.lock().unwrap().push(body.clone());
    let status = axum::http::StatusCode::from_u16(m.check_status).unwrap();
    if body["logprobs"] == true {
        tokio::time::sleep(Duration::from_millis(m.check_ms)).await;
        let top = json!([{"token": "NO", "logprob": 0.75f64.ln()}, {"token": "YES", "logprob": 0.25f64.ln()}]);
        let v = json!({"choices": [{"message": {"content": "NO"}, "logprobs": {"content": [{"top_logprobs": top}]}}]});
        return (status, v.to_string()).into_response();
    }
    let slow = body["messages"][0]["content"] == "slow";
    tokio::time::sleep(Duration::from_millis(if slow { 600 } else { 0 })).await;
    if body["stream"] == true {
        let a = json!({"choices": [{"delta": {"content": "Par"}}]});
        let b = json!({"choices": [{"delta": {"content": "is"}, "finish_reason": m.finish}]});
        let text = format!("data: {a}\n\ndata: {b}\n\ndata: [DONE]\n\n");
        return ([("content-type", "text/event-stream")], text).into_response();
    }
    let v = json!({"choices": [{"message": {"role": "assistant", "content": "Paris"}, "finish_reason": m.finish}]});
    v.to_string().into_response()
}

pub struct Checked {
    pub base: String,
    pub seen: Seen,
    pub dir: TempDir,
}

pub async fn router(m: Model, tweak: impl FnOnce(&mut Config)) -> Checked {
    let seen = Seen::default();
    let app = Router::new()
        .route("/v1/chat/completions", post(handle))
        .route("/v1/responses", post(handle))
        .with_state((m, seen.clone()));
    let url = format!("{}/v1", spawn(app).await);
    let dir = TempDir::new();
    let mut cfg = config(&url, &url, &dir.log());
    cfg.routing.answer_check = AnswerCheck::Log;
    // The other rigs' 300 ms is too close to the delays used here on a busy machine.
    cfg.local.as_mut().unwrap().first_byte_timeout_ms = 10_000;
    tweak(&mut cfg);
    let base = serve(cfg).await;
    Checked { base, seen, dir }
}

pub fn seen(c: &Checked) -> Vec<Value> {
    c.seen.lock().unwrap().clone()
}
