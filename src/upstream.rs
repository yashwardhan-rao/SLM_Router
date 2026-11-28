//! Plain HTTP calls to OpenAI-compatible upstreams. No translation: bytes in, bytes out.

use crate::config::TierCfg;
use bytes::Bytes;
use reqwest::header::HeaderMap;
use serde::Serialize;
use std::time::{Duration, Instant};

/// The HTTP client for one tier. A local tier never goes through a proxy (`HTTP_PROXY`, system
/// settings), so its prompts cannot leave the machine; remote tiers keep the default proxy rules.
/// Redirects are not followed: an OpenAI-compatible API has no reason to send one.
pub fn client(t: &TierCfg) -> reqwest::Client {
    let b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        // A provider that stalls (no bytes for this long) ends the request instead of hanging it.
        .read_timeout(t.read_timeout())
        .redirect(reqwest::redirect::Policy::none());
    let b = if t.local { b.no_proxy() } else { b };
    b.build()
        .expect("reqwest client builds with its default TLS backend")
}

/// The upstream headers a client may act on (rate limits, request ids, body type); others are dropped.
pub fn relayed(h: &HeaderMap) -> HeaderMap {
    h.iter()
        .filter(|(k, _)| {
            let k = k.as_str();
            matches!(k, "retry-after" | "x-request-id" | "content-type")
                || k.starts_with("x-ratelimit-")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

pub struct Reply {
    pub status: u16,
    /// Only what `relayed` keeps.
    pub headers: HeaderMap,
    pub body: Bytes,
    /// Milliseconds until response headers arrived.
    pub ttfb_ms: u64,
}

/// A 2xx event stream whose first chunk has arrived; the rest is still on `resp`.
pub struct StreamHead {
    pub status: u16,
    pub content_type: String,
    pub first: Bytes,
    pub resp: reqwest::Response,
    /// Milliseconds until the first body chunk arrived.
    pub ttfb_ms: u64,
}

pub enum Opened {
    /// A complete response: every non-stream reply, and error replies to stream requests.
    Full(Reply),
    Stream(StreamHead),
}

/// Connection failure or first-byte timeout: the upstream never produced a response.
#[derive(Debug)]
pub struct Unreachable(pub String);

fn unreachable_err(e: reqwest::Error) -> Unreachable {
    // The URL is config, not the client's business: it may name internal hosts.
    Unreachable(e.without_url().to_string())
}

/// Which OpenAI endpoint a request goes to; both are relayed byte for byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Chat,
    Responses,
}

impl Api {
    pub fn path(self) -> &'static str {
        match self {
            Api::Chat => "chat/completions",
            Api::Responses => "responses",
        }
    }
}

fn request<T: Serialize>(
    client: &reqwest::Client,
    base_url: &str,
    api: Api,
    api_key: Option<&str>,
    body: &T,
) -> reqwest::RequestBuilder {
    let url = format!("{}/{}", base_url.trim_end_matches('/'), api.path());
    let rb = client.post(url).json(body);
    match api_key {
        Some(k) => rb.bearer_auth(k),
        None => rb,
    }
}

async fn within<T, F: Future<Output = Result<T, Unreachable>>>(
    limit: Option<Duration>,
    fut: F,
) -> Result<T, Unreachable> {
    match limit {
        Some(d) => tokio::time::timeout(d, fut)
            .await
            .map_err(|_| Unreachable("first-byte timeout".into()))?,
        None => fut.await,
    }
}

pub async fn post_json<T: Serialize>(
    client: &reqwest::Client,
    base_url: &str,
    api: Api,
    api_key: Option<&str>,
    body: &T,
    first_byte: Option<Duration>,
) -> Result<Reply, Unreachable> {
    let rb = request(client, base_url, api, api_key, body);
    let started = Instant::now();
    // Only the headers are timed: a long answer whose headers came early is not a dead upstream.
    let resp = within(first_byte, async {
        rb.send().await.map_err(unreachable_err)
    })
    .await?;
    let ttfb_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let headers = relayed(resp.headers());
    let body = resp.bytes().await.map_err(unreachable_err)?;
    Ok(Reply {
        status,
        headers,
        body,
        ttfb_ms,
    })
}

/// Send a `stream: true` request and wait for the first body chunk (within `first_byte`).
/// Nothing has reached the client yet, so the caller may still fail over.
pub async fn open_stream<T: Serialize>(
    client: &reqwest::Client,
    base_url: &str,
    api: Api,
    api_key: Option<&str>,
    body: &T,
    first_byte: Option<Duration>,
) -> Result<Opened, Unreachable> {
    let rb = request(client, base_url, api, api_key, body);
    let started = Instant::now();
    within(first_byte, async {
        let mut resp = rb.send().await.map_err(unreachable_err)?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let headers = relayed(resp.headers());
            let body = resp.bytes().await.map_err(unreachable_err)?;
            let ttfb_ms = started.elapsed().as_millis() as u64;
            return Ok(Opened::Full(Reply {
                status,
                headers,
                body,
                ttfb_ms,
            }));
        }
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/event-stream")
            .to_string();
        let first = resp
            .chunk()
            .await
            .map_err(unreachable_err)?
            .unwrap_or_default();
        let ttfb_ms = started.elapsed().as_millis() as u64;
        Ok(Opened::Stream(StreamHead {
            status,
            content_type,
            first,
            resp,
            ttfb_ms,
        }))
    })
    .await
}
