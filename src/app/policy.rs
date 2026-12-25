//! Request-level policy and routing / upstream error mapping.

use crate::{
    errors::ApiError,
    routing::{Policy, RouteError},
    upstream::{Api, Reply},
};
use axum::http::{HeaderValue, StatusCode};
use serde_json::Value;

/// A 404/405 without an OpenAI error body means the upstream lacks `/v1/responses`. One *with*
/// an error body (e.g. an unknown `previous_response_id`) is a real answer and is relayed as is.
pub fn unsupported(api: Api, tier: &str, r: &Reply) -> Option<ApiError> {
    let error_body =
        serde_json::from_slice::<Value>(&r.body).is_ok_and(|v| v.get("error").is_some());
    if api != Api::Responses || !matches!(r.status, 404 | 405) || error_body {
        return None;
    }
    let msg = format!("{tier} upstream does not implement /v1/responses");
    Some(
        ApiError::new(StatusCode::NOT_IMPLEMENTED, "invalid_request_error", msg)
            .code("responses_unsupported"),
    )
}

/// The header can narrow `auto`, never change a configured `local-only` or `cloud-only`: asking
/// for the other one is a conflict (400), never silently overridden, so a private request is
/// never sent to the cloud.
pub fn effective_policy(cfg: Policy, header: Option<&HeaderValue>) -> Result<Policy, ApiError> {
    let Some(h) = header else { return Ok(cfg) };
    let want = match h.to_str().ok() {
        Some("auto") => Policy::Auto,
        Some("local-only") => Policy::LocalOnly,
        Some("cloud-only") => Policy::CloudOnly,
        _ => {
            return Err(ApiError::bad_request(
                "X-Router-Policy must be auto, local-only or cloud-only",
            ));
        }
    };
    match (cfg, want) {
        (Policy::Auto, w) => Ok(w),
        (c, w) if w == Policy::Auto || w == c => Ok(c),
        _ => Err(
            ApiError::bad_request("X-Router-Policy conflicts with the configured policy")
                .code("policy_conflict"),
        ),
    }
}

pub fn route_error(e: RouteError) -> ApiError {
    let msg = match e {
        RouteError::PolicyConflict => "requested model conflicts with the routing policy",
        RouteError::ContextExceeded => "prompt exceeds the context of every tier it may use",
        RouteError::NeedsCloud => {
            "previous_response_id, conversation, store and background need a stateful tier"
        }
        RouteError::NoSuchTier => {
            "no tier is configured for the requested model; GET /v1/models lists the ones that are"
        }
    };
    // OpenAI answers an unknown model with 404 `model_not_found`; the other route errors are 400s.
    let status = match e {
        RouteError::NoSuchTier => StatusCode::NOT_FOUND,
        _ => StatusCode::BAD_REQUEST,
    };
    ApiError::new(status, "invalid_request_error", msg).code(e.code())
}
