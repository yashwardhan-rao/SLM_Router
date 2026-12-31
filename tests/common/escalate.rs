//! Fake tiers that answer chat and the answer check, and a router with `answer_check = "escalate"`.

use super::{TempDir, config, ladder_toml, serve, spawn};
use axum::{Json, Router, extract::State, response::IntoResponse, routing::post};
use serde_json::{Value, json};
use slm_router::{config::Config, routing::AnswerCheck};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How one fake tier behaves. `p_no` answers its check requests: None offers neither YES nor NO.
#[derive(Clone, Copy)]
pub struct Up {
    pub status: u16,
    pub check_status: u16,
    pub finish: &'static str,
    pub delay_ms: u64,
    pub p_no: Option<f64>,
}

/// Answers well, and judges its own answer wrong with probability 0.9.
pub const WEAK: Up = Up {
    status: 200,
    check_status: 200,
    finish: "stop",
    delay_ms: 0,
    p_no: Some(0.9),
};

pub struct Tier {
    pub url: String,
    pub seen: Arc<Mutex<Vec<Value>>>,
}

impl Tier {
    pub fn count(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
    pub fn seen(&self, i: usize) -> Value {
        self.seen.lock().unwrap()[i].clone()
    }
}

type Shared = (Up, &'static str, Arc<Mutex<Vec<Value>>>);

async fn handle(
    State((up, tag, seen)): State<Shared>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    seen.lock().unwrap().push(body.clone());
    let code = |s: u16| axum::http::StatusCode::from_u16(s).unwrap();
    if body["logprobs"] == true {
        let top = match up.p_no {
            Some(p) => json!([{"token": "NO", "logprob": p.ln()},
                              {"token": "YES", "logprob": (1.0 - p).ln()}]),
            None => json!([{"token": "Maybe", "logprob": 0.0}]),
        };
        let v = json!({"choices": [{"logprobs": {"content": [{"top_logprobs": top}]}}]});
        return (code(up.check_status), v.to_string()).into_response();
    }
    tokio::time::sleep(Duration::from_millis(up.delay_ms)).await;
    let answer = format!("from {tag}");
    if body["stream"] == true {
        let a = json!({"choices": [{"delta": {"content": answer}, "finish_reason": up.finish}]});
        let text = format!("data: {a}\n\ndata: [DONE]\n\n");
        return ([("content-type", "text/event-stream")], text).into_response();
    }
    let v = json!({
        "choices": [{"message": {"role": "assistant", "content": answer}, "finish_reason": up.finish}],
        "usage": {"prompt_tokens": 100, "completion_tokens": 50, "total_tokens": 150},
    });
    (code(up.status), v.to_string()).into_response()
}

pub async fn tier(up: Up, tag: &'static str) -> Tier {
    let seen = Arc::new(Mutex::new(vec![]));
    let app = Router::new()
        .route("/v1/chat/completions", post(handle))
        .route("/v1/responses", post(handle))
        .with_state((up, tag, seen.clone()));
    let url = format!("{}/v1", spawn(app).await);
    Tier { url, seen }
}

/// Escalation on at threshold 0.8; the local first-byte timeout is raised for a busy machine.
fn turn_on(c: &mut Config) {
    c.routing.answer_check = AnswerCheck::Escalate;
    c.routing.answer_check_threshold = Some(0.8);
}

pub struct Pair {
    pub base: String,
    pub local: Tier,
    pub cloud: Tier,
    pub dir: TempDir,
}

/// The legacy local + cloud pair.
pub async fn pair(local: Up, cloud: Up, tweak: impl FnOnce(&mut Config)) -> Pair {
    let (local, cloud) = (tier(local, "local").await, tier(cloud, "cloud").await);
    let dir = TempDir::new();
    let mut cfg = config(&local.url, &cloud.url, &dir.log());
    turn_on(&mut cfg);
    cfg.local.as_mut().unwrap().first_byte_timeout_ms = 10_000;
    tweak(&mut cfg);
    Pair {
        base: serve(cfg).await,
        local,
        cloud,
        dir,
    }
}

pub struct Three {
    pub base: String,
    /// small, mid, top.
    pub t: [Tier; 3],
    pub dir: TempDir,
}

/// `ladder_toml`'s small (local), mid (300 ms first byte) and top.
pub async fn three(ups: [Up; 3], tweak: impl FnOnce(&mut Config)) -> Three {
    let [a, b, c] = ups;
    let t = [
        tier(a, "small").await,
        tier(b, "mid").await,
        tier(c, "top").await,
    ];
    let dir = TempDir::new();
    let urls = [t[0].url.as_str(), t[1].url.as_str(), t[2].url.as_str()];
    let mut cfg = Config::from_toml(&ladder_toml(urls, &dir.log())).unwrap();
    cfg.resolve_secrets(|k| matches!(k, "MID_KEY" | "TOP_KEY").then(|| "sk".into()));
    turn_on(&mut cfg);
    cfg.tier[0].first_byte_timeout_ms = Some(10_000);
    tweak(&mut cfg);
    Three {
        base: serve(cfg).await,
        t,
        dir,
    }
}

/// Status, reply text, and the headers naming the tier, the reason and what the check did.
pub async fn ask(base: &str, body: &Value) -> (u16, String, [String; 3]) {
    let r = reqwest::Client::new()
        .post(format!("{base}/v1/chat/completions"))
        .json(body)
        .send()
        .await
        .unwrap();
    let h = |n: &str| {
        let v = r.headers().get(format!("x-slm-router-{n}"));
        v.map_or("", |v| v.to_str().unwrap()).to_string()
    };
    let headers = [h("tier"), h("reason"), h("answer-check")];
    let status = r.status().as_u16();
    let v: Value = r.json().await.unwrap();
    let text = v["choices"][0]["message"]["content"].as_str().unwrap_or("");
    (status, text.to_string(), headers)
}
