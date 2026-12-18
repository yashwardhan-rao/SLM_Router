//! `POST /v1/chat/completions`, streaming and non-streaming.

use super::{
    AppState,
    dispatch::{Job, parse_body, serve},
};
use crate::{
    errors::ApiError,
    privacy::is_private,
    schema::{ChatRequest, earlier_user_texts, features},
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

pub async fn chat(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let req: ChatRequest = parse_body(body)?;
    let mut feats = features(&req);
    feats.private = is_private(&req, &s.cfg.routing);
    feats.earlier_user_texts = earlier_user_texts(&req, s.cfg.routing.context_turns);
    let hdr = headers.get("x-session-id").and_then(|v| v.to_str().ok());
    let (sid, source) = session_id(hdr, &req);
    // Typed parse validates the shape; re-serialising keeps unknown fields via `extra`.
    let mut body = serde_json::to_value(&req).expect("a parsed ChatRequest serialises");
    let hide_usage = s.cfg.server.request_stream_usage && request_usage(&mut body)?;
    let job = Job {
        api: Api::Chat,
        body,
        feats,
        sid,
        source,
        hide_usage,
    };
    serve(s, &headers, job).await
}

/// Ask a streaming upstream for its usage chunk, so token counts are exact rather than estimated.
/// Returns true when the client did not ask for that chunk itself and it must be hidden from it.
/// Non-streaming bodies are left untouched, whatever their `stream_options`.
fn request_usage(body: &mut Value) -> Result<bool, ApiError> {
    if body["stream"] != true {
        return Ok(false);
    }
    let opts = &body["stream_options"];
    if !(opts.is_null() || opts.is_object()) {
        return Err(ApiError::bad_request("stream_options must be an object"));
    }
    if opts["include_usage"] == true {
        return Ok(false);
    }
    body["stream_options"]["include_usage"] = Value::Bool(true);
    Ok(true)
}
