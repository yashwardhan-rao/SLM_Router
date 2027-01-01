//! The axum application: bearer auth, `/health`, `/api/requests`, `/v1/models`, `/v1/chat/completions`, `/v1/responses`.

mod api;
mod chat;
mod check;
mod defaults;
mod dispatch;
mod guard;
mod limit;
mod policy;
mod responses;
mod sse;
mod stream;
mod target;
mod telemetry;

use crate::{
    circuit::Breaker,
    config::{Config, TierCfg},
    errors::ApiError,
    logging::Logger,
    session::PinStore,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{StatusCode, header::AUTHORIZATION},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::sync::{Arc, atomic::AtomicU64};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

pub struct AppState {
    pub cfg: Config,
    /// One per tier, same order as `ladder`: each has its own timeouts and proxy rules.
    pub clients: Vec<reqwest::Client>,
    /// The shared request-body budget, in KiB; see `limit`.
    pub bodies: Semaphore,
    pub body_budget_kib: u32,
    pub pins: PinStore,
    pub logger: Logger,
    /// The opt-in prompts file (`log.prompts_path`).
    pub prompts: Option<Logger>,
    pub seq: AtomicU64,
    /// Cloned by every request in progress; see `check::Turn`.
    pub busy: Arc<()>,
    /// The tiers, cheapest first; `cfg.routing.tiers` holds the matching specs.
    pub ladder: Vec<TierCfg>,
    /// One per tier, same order as `ladder`.
    pub breakers: Vec<Breaker>,
}

pub fn router(mut cfg: Config) -> Router {
    let ladder = cfg.serving_ladder();
    let body_limit = cfg.server.max_body_bytes;
    let clients = ladder.iter().map(crate::upstream::client).collect();
    let body_budget_kib = limit::budget_kib(cfg.server.max_inflight_body_bytes);
    let state = Arc::new(AppState {
        pins: PinStore::new(
            Duration::from_secs(cfg.session.ttl_secs),
            cfg.session.max_pins,
        ),
        logger: Logger::new(&cfg.log.path),
        prompts: cfg.log.prompts_path.as_deref().map(Logger::private),
        seq: AtomicU64::new(0),
        busy: Arc::new(()),
        breakers: ladder
            .iter()
            .map(|t| {
                let cooldown = Duration::from_millis(t.breaker_cooldown_ms);
                Breaker::new(t.breaker_failures, cooldown)
            })
            .collect(),
        ladder,
        clients,
        bodies: Semaphore::new(body_budget_kib as usize),
        body_budget_kib,
        cfg,
    });
    Router::new()
        .route("/v1/chat/completions", post(chat::chat))
        .route("/v1/responses", post(responses::responses))
        // Only these two carry a body, so the routes below answer even when the budget is spent.
        .route_layer(from_fn_with_state(state.clone(), limit::reserve))
        .route("/health", get(health))
        .route("/api/requests", get(api::requests))
        .route("/v1/models", get(models))
        .fallback(not_found)
        .method_not_allowed_fallback(wrong_method)
        .layer(DefaultBodyLimit::max(body_limit))
        .layer(from_fn_with_state(state.clone(), auth))
        .with_state(state)
}

async fn auth(State(s): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    if let Some(key) = &s.cfg.server.api_key {
        let sent = req
            .headers()
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        // The auth scheme is case-insensitive (RFC 7235); `to_str` guarantees ASCII, so 7 is a boundary.
        let token = sent
            .filter(|v| {
                v.get(..7)
                    .is_some_and(|p| p.eq_ignore_ascii_case("bearer "))
            })
            .map(|v| &v[7..]);
        // `ct_eq` is constant-time in the bytes; only a length mismatch returns early.
        if !token.is_some_and(|t| bool::from(t.as_bytes().ct_eq(key.as_bytes()))) {
            return ApiError::unauthorized().into_response();
        }
    }
    next.run(req).await
}

// OpenAI SDKs read `error.message`, so even unknown routes get the error body, not an empty 404.
async fn not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "invalid_request_error",
        "no such endpoint",
    )
    .code("unknown_url")
}

async fn wrong_method() -> ApiError {
    ApiError::new(
        StatusCode::METHOD_NOT_ALLOWED,
        "invalid_request_error",
        "method not allowed on this endpoint",
    )
    .code("method_not_allowed")
}

/// Each tier's circuit breaker, from memory: no upstream is called, so it answers while one is down.
async fn health(State(s): State<Arc<AppState>>) -> Json<Value> {
    let now = std::time::Instant::now();
    let tiers: Vec<Value> = (s.ladder.iter().zip(&s.breakers))
        .map(|(t, b)| json!({"name": t.name, "circuit": b.status(now)}))
        .collect();
    Json(json!({"status": "ok", "tiers": tiers}))
}

/// `auto`, the `local` / `cloud` aliases that have a tier to resolve to, and every tier name.
async fn models(State(s): State<Arc<AppState>>) -> Json<Value> {
    let has = |local: bool| s.ladder.iter().any(|t| t.local == local);
    let aliases = [("auto", true), ("local", has(true)), ("cloud", has(false))];
    let mut names: Vec<&str> = aliases.iter().filter(|a| a.1).map(|a| a.0).collect();
    for t in &s.ladder {
        if !names.contains(&t.name.as_str()) {
            names.push(&t.name);
        }
    }
    let data: Vec<Value> = names
        .iter()
        .map(|m| json!({"id": format!("slm-router/{m}"), "object": "model", "created": 0, "owned_by": "slm-router"}))
        .collect();
    Json(json!({"object": "list", "data": data}))
}
