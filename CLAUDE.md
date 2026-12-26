# SLM_Router

Headless, OpenAI-compatible LLM router. Routes each `/v1/chat/completions` and `/v1/responses` request to a local Ollama model or a cloud model (or any number of `[[tier]]` entries) based on complexity and policy. Both targets speak OpenAI-compatible `/v1/chat/completions`, so there is no provider translation layer. The router itself is headless; `dashboard/` is a separate React app that reads `GET /api/requests` (the newest request-log rows) and `GET /health`, behind the same bearer auth.

`README.md` is the short user-facing overview, `docs/*.md` the user guides it links to, and `SPEC.md` the behaviour reference. All can lag the code: check `src/` before assuming something is implemented.

## Stack

- Rust (stable, 2024 edition), axum, tokio, reqwest, serde / serde_json, clap
- Upstream calls are plain HTTP to OpenAI-compatible endpoints (Ollama `/v1`, cloud `/v1`). No LiteLLM, no provider SDKs.
- Rule 5 (difficulty) is keyword cues plus a small classifier embedded from `assets/rule5.bin`, trained by `scripts/train.py`. No ONNX.

## Conventions

- Validate every request at the boundary with typed serde structs. Reject unknown or malformed input with a 4xx. Upstream replies are relayed byte for byte, not re-validated.
- Pass unrecognised request fields through to the upstream untouched (`#[serde(flatten)]` extras) so the proxy stays drop-in.
- Return structured errors with correct HTTP status codes (OpenAI-style error body).
- No `TODO: implement later` stubs in core routing paths.
- Keep routing decisions pure and testable: classifier in, policy in, model choice out. No I/O inside the decision function.
- Log every routing decision (chosen tier, reason, latency) as structured JSON.

## Modularity

- Keep every file under 200 lines. When one grows past that, split it: upstream clients, routing stages, and schemas each get their own module.

## Verification

- The single fast check is `cargo clippy --all-targets -- -D warnings && cargo test`. Run it before saying a change works. It must need no network and no running Ollama; fake upstreams in tests.
- Do not claim an endpoint works until you have called it.

## Git

- Conventional Commits: `feat:`, `fix:`, `refactor:`, `docs:`, `chore:`, `test:`.
- The commit body explains why the change was made, not only what changed.
- Never commit `.env` or API keys.
