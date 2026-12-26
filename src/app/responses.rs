//! `POST /v1/responses`, streaming and non-streaming. The body is forwarded with the same
//! fields (bar `model`); a chat-shaped view of it drives routing and session fingerprinting.

use super::{
    AppState,
    dispatch::{Job, parse_body, serve},
};
use crate::{
    errors::ApiError,
    privacy::private_value,
    schema::{earlier_user_texts, features, responses_view, stateful},
    session::session_id,
    upstream::Api,
};
use axum::{
    body::Bytes,
    extract::{State, rejection::BytesRejection},
    http::HeaderMap,
    response::Response,
};
use serde_json::Value;
use std::sync::Arc;

pub async fn responses(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let body: Value = parse_body(body)?;
    let view = responses_view(&body)
        .map_err(|e| ApiError::bad_request(format!("invalid request body: {e}")))?;
    let mut feats = features(&view);
    feats.requires_cloud = stateful(&body);
    // The body itself, not the view, which leaves out item types routing has no use for.
    let private = |field: &str| private_value(&body[field], &s.cfg.routing);
    feats.private = private("input") || private("instructions");
    feats.earlier_user_texts = earlier_user_texts(&view, s.cfg.routing.context_turns);
    let hdr = headers.get("x-session-id").and_then(|v| v.to_str().ok());
    let (sid, source) = session_id(hdr, &view);
    let job = Job {
        api: Api::Responses,
        body,
        feats,
        sid,
        source,
        hide_usage: false,
    };
    serve(s, &headers, job).await
}
