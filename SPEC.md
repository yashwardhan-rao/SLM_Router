# SLM_Router v1 Spec

## Problem Statement

Developers who run a local Ollama model and also pay for a cloud model send every request to the cloud, because switching by hand is tedious and risky. They overpay for simple requests, lose privacy on sensitive ones, and have no record of what a local model could have saved them. Naive per-request routing also lets a conversation bounce between models from turn to turn. Many popular gateways are heavy, need a UI or database, or translate between provider formats.

## Solution

SLM_Router v1 is a headless, single-binary, OpenAI-compatible proxy. A client points any OpenAI SDK at it and calls `/v1/chat/completions` as normal. The router picks between a local Ollama model and a cloud model (since v0.6.0, any cost-ordered ladder of OpenAI-compatible tiers), all reached over OpenAI-compatible `/v1`, so there is no provider translation. The choice comes from a small ordered set of cheap heuristics and a privacy policy. A session that has started on a target stays pinned to it so warm caches are reused. Every request appends one metadata-only line to a local JSONL log, and the `stats` and `report` commands report latency and the cloud spend avoided. There is no UI, database, or background service. The whole project is checked by one fast, offline command.

## User Stories

1. As an app developer, I want to point my existing OpenAI SDK at the router by changing only `base_url`, so that I adopt it without code changes.
2. As an app developer, I want unknown request fields passed through to the upstream untouched, so that new OpenAI parameters keep working.
3. As an app developer, I want streaming (`stream: true`) responses relayed as-is, so that chat UIs and IDEs feel responsive. (Since v0.5.0 the one exception is the usage chunk the router requests for itself, hidden from clients that did not ask for it.)
4. As an app developer, I want non-streaming responses to work identically to streaming ones in routing and logging, so that I can choose either.
5. As an app developer, I want `/v1/models` to list `slm-router/auto`, `slm-router/local` and `slm-router/cloud`, so that SDKs and model pickers discover the router.
6. As an app developer, I want to force a target by setting `model` to `slm-router/local` or `slm-router/cloud`, so that I can override routing per request.
7. As an app developer, I want any other `model` value treated as auto, so that apps hard-coded to a vendor model name still work.
8. As an app developer, I want simple short prompts answered by the local model, so that I stop paying for trivial requests.
9. As an app developer, I want long prompts and reasoning-style prompts sent to the cloud model, so that quality holds on hard requests.
10. As an app developer, I want requests with images, tools, `tool_choice` or JSON-schema `response_format` sent to cloud by default, so that small local models are not trusted with unreliable features.
11. As a power user with a capable local model, I want a `local_supports_tools` setting (and, since v1.2.0, per-tier `supports_tools` and `supports_vision`), so that I can keep tool-using requests local even when the model takes no images.
12. As an app developer, I want prompts that exceed the local context limit routed to cloud, so that requests do not fail on the local model.
13. As an app developer, I want every response to say which model answered, so that I can see the routing from the client side.
14. As an app developer, I want multi-turn conversations to stay on the same target, so that a conversation does not switch models between turns.
15. As an app developer, I want to send `X-Session-Id` to define a session explicitly, so that pinning is exact.
16. As an app developer, I want a session derived automatically from the system prompt and first user message when I send no header, so that pinning works with unmodified clients.
17. As an app developer, I want a conversation that outgrows the local model to escalate to cloud and stay there, so that I never bounce back to a cold cache.
18. As an app developer, I want a session never to move from cloud back to local, so that quality does not silently degrade mid-conversation.
19. As an app developer, I want pins to expire after a configurable idle TTL, so that they match how long Ollama keeps the model resident.
20. As an operator, I want the pin table bounded in size with LRU eviction, so that memory cannot grow without limit.
21. As an operator, I want pins held only in memory, so that there is no state to migrate or leak.
22. As a privacy-conscious user, I want a `local-only` policy that forbids all cloud calls, so that sensitive data never leaves my machine.
23. As a privacy-conscious user, I want a 503 in the OpenAI error shape when local-only is set and local fails, so that nothing leaks to cloud as a fallback.
24. As a cost-conscious user, I want a `cloud-only` policy, so that I can bypass the local model entirely when I need to.
25. As an operator, I want a config default policy that clients can only tighten via `X-Router-Policy`, never loosen, so that a client cannot break my privacy rule.
26. As an app developer, I want a 400 when my forced model conflicts with the effective policy, so that I learn about the conflict instead of getting a surprise route.
27. As an app developer, I want a request to fail over to cloud automatically when Ollama is down, refuses connections, returns a 5xx, or sends no first byte in time, so that my app stays available.
28. As an operator, I want the local `first_byte_timeout_ms` configurable with a default of 15000, so that cold model loads do not trigger false failovers.
29. As an operator, I want connection-refused to fail over immediately, so that "Ollama isn't running" costs no waiting.
30. As an operator, I want failover only before any bytes reach the client, so that responses are never spliced from two models.
31. As an app developer, I want cloud 429 and 5xx errors passed through with their original status and body, so that my existing retry logic works.
32. As an operator, I want no automatic fallback from cloud to local, so that quality never downgrades silently.
33. As an app developer, I want a mid-stream upstream failure to end the stream with an OpenAI-style error event, so that my client can detect and handle it.
34. As an operator, I want a client disconnect to cancel the upstream request immediately, so that I do not burn tokens or GPU on abandoned requests.
35. As an operator, I want partial token counts logged for disconnected and failed streams, so that the stats stay honest.
36. As an operator, I want the proxy bound to `127.0.0.1` by default, so that I do not expose an open LLM gateway by accident.
37. As an operator, I want the router to refuse to start on a non-loopback address unless `ROUTER_API_KEY` is set, so that a network-reachable router is never unauthenticated.
38. As an operator, I want an optional bearer token for clients of the router, so that I can share it on a trusted network.
39. As an operator, I want cloud API keys read only from environment variables, or (since v1.1.0) the `.env` file next to the config, and never forwarded from client headers, so that secrets stay server-side.
40. As an operator, I want one TOML config file located by `--config`, `ROUTER_CONFIG`, `./slm-router.toml`, or (since v1.1.0) the one `slm-router setup` writes in the user config folder, so that setup is one file and every command finds it from any directory.
41. As an operator, I want a missing or invalid config to exit non-zero with a clear message, so that misconfiguration is caught at startup, not at the first request.
42. As an operator, I want routing thresholds and the reasoning-cue list in config, so that I can tune routing without a rebuild.
43. As an operator, I want a `serve --warmup` flag that sends one tiny request to the local model at startup, so that the first real request is not the cold load.
44. As a user, I want one JSONL line per request with timestamp, request id, session id and source, policy, target, reason, failover and pin flags, so that every routing decision is explainable.
45. As a user, I want TTFB and total latency in each line, so that I can compare local and cloud speed.
46. As a user, I want prompt and completion token counts, flagged when estimated, so that I know how much to trust the numbers.
47. As a user, I want a `saved_usd` figure per request, calculated as what the cloud model would have cost, so that I can see the savings.
48. As a user, I want `saved_usd` left null when no pricing is configured, so that I am never shown invented numbers.
49. As a user, I want `slm-router stats` to print request counts by target, failovers, percent local, tokens kept local, total saved and p50/p95 latency per target, so that I get the picture in one command.
50. As a user, I want `stats --since <duration>`, so that I can look at today or this week.
51. As a privacy-conscious user, I want logs to contain metadata only, never prompt or completion text or keys, so that the log is safe to keep and share. (Since v1.2.0, prompt text goes only to the separate, opt-in `log.prompts_path` file.)
52. As an operator, I want a log-write failure to warn on stderr without failing the request, so that logging problems never take down traffic.
53. As an operator, I want log lines versioned with `v: 1`, so that the schema can evolve.
54. As a contributor, I want one command (`cargo clippy --all-targets -- -D warnings && cargo test`) that runs offline in seconds, so that I can verify every change.
55. As a contributor, I want the routing decision as a pure function with no I/O, so that every rule is unit-testable.
56. As a contributor, I want every file under 200 lines, so that the codebase stays navigable for people and agents.
57. As a developer embedding the logic, I want `decide()` importable as a library, so that I can reuse the routing without the HTTP server.
58. As a user, I want measured cloud spend next to the `saved_usd` estimate, from the cloud's own token counts at the config's prices, with unpriced and estimated requests counted, so that I can tell what the cloud cost from what local is guessed to have saved. (Since v1.3.0.)

## Implementation Decisions

**Stack**
- Rust. axum and tokio for serving, reqwest for upstream calls, serde for typed request/response boundaries, clap for the CLI. No provider SDKs, no LiteLLM.
- Both upstreams are OpenAI-compatible `/v1/chat/completions`: Ollama's OpenAI endpoint and any OpenAI-compatible cloud endpoint (OpenAI, Groq). No request or response translation. Anthropic's compatibility endpoint is not supported: it rejects fields OpenAI clients commonly send (see the example config).
- Unknown request fields are preserved and forwarded. Known fields the router reads (model, messages, stream, tools, tool_choice, response_format) are typed.

**Tiers (v0.6.0)**
- `[[tier]]` entries form a ladder in config order, cheapest first; it is never re-sorted. Each tier has a name, base URL, model, optional key env var, and flags: `local` (on this machine), `supports_tools` (tools, `tool_choice`, JSON-schema output), `supports_vision` (since v1.2.0: images and files; unset copies `supports_tools`), `max_context_tokens`, `stateful` (keeps `/v1/responses` state), `hard` (may take prompts Rule 5 calls hard), optional input/output prices (both or neither, >= 0), first-byte timeout (`first_byte_timeout_ms`, default 15000 for local tiers, none otherwise; it covers the response headers, plus the first chunk of a stream, never the rest of the body), a per-read timeout (`read_timeout_ms`, default 120000; it also limits how long a streaming client may stop reading) and its own circuit breaker (`breaker_failures` default 2, 0 disables; `breaker_cooldown_ms` default 30000, capped at a day). Both timeouts must be > 0, and since v1.5.0 `base_url` must start with `http://` or `https://` (without one, every request failed as unreachable). A tier named `local` must be `local = true` and one named `cloud` must not. Every upstream connection has a 10 s connect timeout and follows no redirects; local tiers never use an HTTP proxy, while remote tiers honour the usual proxy variables.
- The legacy `[local]` + `[cloud]` form desugars to a two-tier ladder named `local` and `cloud` with v0.5.0 behaviour: cloud supports tools, any context, stateful and hard, uses `[pricing]`, and has no breaker. The two forms cannot be mixed.
- Routing picks the cheapest tier the policy allows (`local-only`: local tiers, `cloud-only`: the rest) that passes, in order, the stateful, capability, context and Rule 5 checks. The logged reason is the first check the cheapest allowed tier fails. If no tier passes all, Rule 5 is dropped and then capability, taking the highest tier left; if none can serve the stateful and context needs, 400. A policy that allows no tier is a policy conflict, and one that allows exactly one tier logs `policy`.
- `slm-router/<name>` forces a tier. `slm-router/local` and `slm-router/cloud` force the cheapest local or non-local tier, unless a tier has that name, and return 400 `model_not_found` when there is no such tier. Any other `slm-router/<name>` that names no tier, such as a typo, is also a 400 `model_not_found` (since v1.2.0; before, it routed as `slm-router/auto`). `/v1/models` lists `auto`, the aliases that resolve, and every tier name.
- Pins store a tier and only move up. A request below its pin goes to the cheapest tier at or above the pin that can serve it, or ignores the pin when none can.
- Failover (not for forced requests) walks up to the next allowed tier that can serve the request, preferring one with the needed capabilities. The logged reason is the first hop's: `circuit_open`, `local_unavailable` (local tier unreachable or 5xx) or `tier_unavailable` (remote tier). Since v1.2.0, a tier with `failover_on_429 = true` (default false) also fails over on a 429, logged the same way; a 429 never counts toward the breaker. With nothing left above, an open circuit or a dead local tier returns 503; a remote tier's own reply is relayed, or 502 if unreachable.
- Saved USD is the top tier's cost minus the serving tier's. An unpriced local tier costs zero; an unpriced remote tier, or an unpriced top tier, gives null.

**Targets and model field**
- The original two targets, `local` and `cloud`, each with a base URL and a model name from config, are since v0.6.0 the legacy form of a tier ladder; see **Tiers** above. Both forms are supported in 1.x.
- The client's `model` is rewritten to the chosen target's model. Reserved values: `slm-router/local`, `slm-router/cloud`, `slm-router/auto`. Any other value means auto. The model list endpoint returns `slm-router/auto`, the aliases that resolve, and every tier name.

**Routing core (pure, no I/O)**
- One function takes request features, effective policy and session state and returns a decision (target plus a named reason). Rules are ordered, first match wins:
  1. Forced target (model field or policy). The stricter of the two wins; a conflict returns 400.
  2. Existing pin, with one-way local-to-cloud escalation only.
  3. Capability: images, tools, tool_choice, or JSON-schema response format go to cloud unless `local_supports_tools` is set. On a `[[tier]]` ladder, tools, tool_choice and JSON schema need `supports_tools`, and images and files need `supports_vision`. `Features` carries `needs_tools` and `needs_vision`; a caller that sets only `needs_capabilities` needs both.
  4. Context: estimated tokens above `local_max_context_tokens` go to cloud.
  5. Complexity: cloud if estimated prompt tokens exceed `complex_prompt_tokens` (default 1500), or the last user message scores at least `complexity_threshold` (default 2): +2 for any reasoning cue, +1 per distinct hint cue (at most +2), +1 for code, +1 for big-O. Cues match whole words, both cue lists are configurable, and they only count in a message longer than `cue_min_chars`. Failing that, cloud with reason `classifier` if the Rule 5 classifier gives the last user message a probability of at least `classifier_threshold` (default: the value calibrated into the model; above 1.0 disables it). Since v1.2.0, `routing.context_turns` (default 0) applies the same cue and classifier checks to that many earlier user messages, newest first, each scored alone with its own token estimate; the request is hard if any of them is, with the first such message's reason. The logged `classifier_score` is then the highest score among the messages checked.
  6. Default: local.
- Token estimate is by symbol density (letter runs, digit runs, symbols) plus 4 per message, documented as approximate. No tokenizer dependency. Rule 4 and the forced-local context check keep 512 tokens free for the reply; `local_max_context_tokens` defaults to 4096.
- The reason string is the rule name and is what gets logged.

**Rule 5 classifier**
- L2 logistic regression trained offline by `scripts/train.py` on synthetic prompts, each labelled by a judge model on whether the local model's own answer was good enough. It is embedded in the binary (`assets/rule5.bin`) and decoded once, so scoring does no I/O.
- Features of the last user message, identical in `src/routing/features.rs` and `scripts/features.py` (pinned by parity fixtures):
  - Words: lowercase, split on anything that is not a letter or digit.
  - Sparse: word unigrams (`w:`+word), word bigrams (`b:`+w1+` `+w2) and char 3- to 5-grams of ` `+word+` ` (`c:`+gram), each hashed with FNV-1a 32 into 2^16 buckets and counted once. The sparse dot product is divided by sqrt(active buckets), and is 0 when there are none.
  - Dense: `is_code`, `big_o`, `min(cue_score, 4) / 4`, `min(log2(max(tokens, 1)), 12) / 12`, where tokens is the last message's estimate + 4, never the conversation's.
- Probability: `sigmoid(bias + sparse + dense . w_dense)`.
- Binary format, little-endian, 65,574 bytes: magic `SLR5`, u16 version (1), u32 bucket count (65536), f32 sparse scale, f32 bias, f32 calibrated threshold, 4 x f32 dense weights, then 65536 x i8 sparse weights (weight = i8 x scale).
- The threshold is calibrated on the dev split only: the lowest value that sends no easy prompt to cloud, plus 0.02. The holdout split is never used to train or tune.
- `slm-router calibrate [--labels FILE]` tunes the threshold on the user's own prompts (the default file is the one `label` writes; see **Logging and stats**). Input is JSONL `{"prompt", "label": "local" | "cloud"}`, other fields ignored, blank lines skipped; a malformed line or unknown label is an error naming its 1-based line. Each prompt is scored as a one-message request, exactly as the log's `classifier_score` (even when the configured threshold disables the classifier). Prompts over `complex_prompt_tokens` are skipped and counted. Rule 5 is applied as the router applies it: a row goes to cloud when its cues reach `complexity_threshold` or its score reaches the threshold. Candidate thresholds are one per gap between distinct scores (midway, on 3 decimals; above the top score, that score plus 0.02; ties are never split), and the suggestion is the candidate that best meets the target: by default the best F1 with `cloud` as the positive class (ties: higher local retention; needs at least one `cloud` row); with `--min-local-recall R`, the most `cloud` rows caught among candidates keeping at least R of `local` rows local (an error if cues alone make R unreachable); with `--max-false-local F`, the most `local` rows kept among candidates keeping at most F of `cloud` rows local. The two flags take 0 to 1 and exclude each other. No scored `local` row is an error. Before the suggestion it prints a table of threshold, local retention, false-local rate and accuracy for the suggestion, the current threshold, and the strict rule (the most `local` rows kept, then the most `cloud` rows caught: the `scripts/train.py` rule). It notes when the value is above 1.0 (disables the classifier) and warns under 20 `local` rows. It never writes the config and does no I/O beyond reading the two files.

**Policy**
- Values: `auto` (default), `local-only`, `cloud-only`. Set in config and narrowed per request via `X-Router-Policy`. Under `auto` the header picks any policy; under `local-only` or `cloud-only` a header naming the other one is a 400 `policy_conflict`, never overridden. A header can never loosen the config.
- Under `local-only`, capability and context rules do not push to cloud; context overflow returns 400 `context_length_exceeded`, and local failure returns 503.
- Private content (since v1.2.0): when the effective policy is `auto` and the model is not forced, a request whose messages or tool-call arguments hold a secret (`routing.detect_secrets`, default true), personal data (`routing.detect_personal_data`, since v1.2.0, default false) or a `routing.private_cues` word routes as `local-only`, and the log records `local-only`. Secrets are a key with a known provider prefix followed by at least 16 key characters including a digit, a PEM private key, or a `NAME=value` assignment anywhere in a line (since v1.3.0; before, only at a line's start). Its name is the upper-case run right before the `=`, not glued to a letter, digit or `.` before it (so `myPASS=` and `self.PASSWORD =` are not names), with a `_`-separated part SECRET, TOKEN, PASSWORD, PASSWD or PASS, or a part KEY or APIKEY. The value must have both letters and digits when the name is a KEY name or does not start the line (after an optional `export`), so `PRIMARY_KEY=customer_id` and `const TOKEN = process.env.TOKEN;` are not secrets. Its value is the text inside the quotes when quoted (a backslash escapes a quote), else up to the next whitespace with a trailing `;` or `,` and up to two `=` of base64 padding removed; it has 8 or more characters, is not all digits, and holds none of `()[]{}<>$=` or backtick. So code such as `API_KEY = os.getenv("API_KEY")` is not a secret, and a quoted passphrase is. Personal data is an email address (a non-empty local part right before `@`, and a domain of two or more labels whose last is at least 2 letters; not when the domain is followed by `:`, ends in a common file extension such as `png` or `js`, or is `example.com`, `.org`, `.net` or under one), or a phone number (10 to 15 digits starting a token: with a leading `+`, in any grouping; without one, 2 to 4 groups of at most 5 digits, the last of at least 3, separated by at most 2 of space, `-`, `.`, `(`, `)`; dot-separated needs 3 groups and one of 4 or more digits, groups of equal width separated only by spaces (a number list such as `1024 2048 4096`) do not count, and a run followed by a letter or `:` does not count). Names are not detected. Cues match like the rule 5 cues. With no local tier, such a request is a 400 `policy_conflict`. `routing::narrowed` applies this, and `decide()` calls it, from `Features.private`.

**Sessions and pinning**
- Session id comes from `X-Session-Id` when present, otherwise a one-way hash of the system prompt plus first user message. The log records which source was used.
- In-memory table with idle TTL (config, default 300 s, documented as "match your OLLAMA_KEEP_ALIVE"), max size (default 10,000) and LRU eviction. TTL refreshes on each successful auto-routed request (failovers, forced requests and error replies neither pin nor refresh). Concurrent requests on one session are allowed; the highest tier any of them reaches wins the pin. Nothing is persisted.
- A pin to local may move to cloud by escalation. Failovers do not pin. A pin to cloud never moves to local.

**Failure handling**
- Local connection refused, 5xx, or no response headers (or, when streaming, no first chunk) within the local `first_byte_timeout_ms` (default 15000) fails over to cloud, only before any bytes are sent to the client. The reason is `local_unavailable`, and the session is not pinned.
- A circuit breaker opens after `breaker_failures` (default 2) consecutive local failures (unreachable or 5xx). For `breaker_cooldown_ms` (default 30000) local is skipped, then one probe is let through. A skipped auto request fails over with reason `circuit_open` and `failed_over` set. A skipped forced-local or `local-only` request returns 503.
- `GET /health` (since v1.4.0) returns 200 with `{"status": "ok", "tiers": [{"name", "circuit"}]}`, one entry per tier in ladder order, where `circuit` is `closed`, `open` (the tier is being skipped) or `half_open` (its cooldown is over and a probe is in flight or next). It reads the breakers only: it calls no tier and never takes the probe. It is behind the same bearer auth as every other route.
- Every reply relayed from a tier carries `x-slm-router-tier` (the tier that finally answered) and `x-slm-router-reason` (the logged reason) (since v1.1.0), and `x-slm-router-request-id`, the log row's `request_id` (since v1.4.0), which `label --id` takes. This covers full and streamed replies, and that tier's own error replies too. Errors the router makes itself do not carry them. `failed_over` is true exactly when the reason is `local_unavailable`, `tier_unavailable` or `circuit_open`.
- Errors from the tier that finally answers are the client's errors: status, body and the headers `content-type`, `retry-after`, `x-ratelimit-*` and `x-request-id` pass through unchanged (other upstream headers are dropped), with no retry. The only cross-tier fallback is the pre-first-byte failover up the ladder (see **Tiers**, including `failover_on_429`); forced requests and the top tier never fall back. A router-originated 502 never includes the upstream URL.
- Mid-stream upstream failure ends the SSE stream with an OpenAI-style error event and logs a partial record. Client disconnect cancels the upstream request and logs tokens counted so far. There is no mid-stream failover.
- All router-originated errors use the OpenAI error body shape with correct HTTP status codes. Since v1.5.0 that includes an unknown path (404 `unknown_url`) and a wrong method (405 `method_not_allowed`), which used to be empty bodies, and a 401 carries code `invalid_api_key`. `/v1/models` entries carry `created: 0`, which typed SDKs require.
- Request bodies are bounded twice: one body by `server.max_body_bytes` (413 above it), and all open requests together by `server.max_inflight_body_bytes` (default 256 MiB, at least `max_body_bytes`). Each request reserves its `Content-Length`, or `max_body_bytes` without one, after auth and before its body is read, and holds it until its response is ready. A request that does not fit waits; it is never rejected for this.

**Streaming**
- Server-sent events are relayed as received for both targets. Token counts come from the final usage chunk, or the local estimate (flagged) if the provider omits it.
- Streamed chat requests get `stream_options.include_usage: true` (other `stream_options` keys are kept), so the upstream sends a usage chunk. If the client did not set it, that `choices: []` chunk and its blank line are dropped from the relayed stream; no other byte is changed. On a streamed request, a `stream_options` that is not an object or null is rejected with 400; non-streamed bodies are forwarded as received. `server.request_stream_usage = false` turns all of this off. `/v1/responses` streams already carry usage and are untouched.
- Since v1.2.0, a tier with `reasoning_effort` set (one of `none`, `minimal`, `low`, `medium`, `high`, `xhigh`; anything else fails config load) gets it as `reasoning_effort` on chat completions and as `reasoning: {"effort": ...}` on `/v1/responses`. It is added only when the client's body has neither a `reasoning_effort` nor a `reasoning` key; a client's own value is never changed. It is set per attempt, so on failover the next tier gets its own value, or the key is removed when that tier has none.
- Likewise `max_completion_tokens` (> 0): sent as `max_completion_tokens` on chat completions and `max_output_tokens` on `/v1/responses`, only when the body has none of `max_tokens`, `max_completion_tokens` or `max_output_tokens`, and set per attempt in the same way. It is a ceiling the upstream enforces, not a length the model sees. Setup's Groq preset writes 16384, because Groq otherwise stops `openai/gpt-oss-120b` at 3072 tokens, reasoning included. `slm-router ask` prints a note when an answer ends with `finish_reason: "length"`.

**Security**
- Binds to loopback by default. Binding elsewhere (`--bind` or `server.bind`) requires `ROUTER_API_KEY`, otherwise startup fails.
- Optional bearer token protects the router. The `Bearer` scheme is matched case-insensitively and the token in constant time. Cloud keys are read from the environment variable named in config. Since v1.1.0, a variable that is unset or empty there is read from the `.env` file next to the config instead. A real environment variable always wins. When both places set a key and the values differ, a warning on stderr names the variable and says how to remove a stale one. That file holds `KEY=VALUE` lines, which may carry an `export ` prefix and one pair of quotes; lines that do not parse are skipped, because the folder may hold another app's `.env`. `serve` refuses to start when a named variable is found in neither place. `ROUTER_API_KEY` is found the same way by `serve`, and by `ask` when `ask` finds the router through the config. With `--url`, `ask` reads the environment only. The client's Authorization header is never forwarded upstream.
- Header-derived session ids are logged as sent; fingerprint ids are a hash keyed per process, so they cannot be recomputed from a guessed prompt and change on restart.

**Config and CLI**
- Single TOML file with an optional top-level `version` (absent or 1; any other value is rejected at load, since v0.9.0-rc.1) and sections for server, local + cloud or `[[tier]]`, routing, pricing, session and log. Secrets are never in the file; the config names the env var (set in the environment or in the `.env` beside the config). Loaded once at startup into typed, validated structs; no hot reload. Invalid config exits non-zero with a clear message.
- CLI subcommands: `serve` (with `--warmup` and `--bind`; it stops on Ctrl+C or SIGTERM once open requests finish), `stats`, `report [--since] [--json]`, `calibrate [--labels FILE]` and `init [--path] [--force]` (all since v0.9.0-rc.1; `--labels` optional since v1.2.0), `label local|cloud [--id]` (since v1.2.0), plus a hidden `route --prompts FILE` for benchmarks. `init` writes the example config compiled into the binary. It refuses an existing file without `--force`, never creates directories, and writes a temp file in the target's directory that is renamed into place.
- `setup [--path] [--force]` (since v1.1.0) is interactive.
  - It lists the models in Ollama (`OLLAMA_HOST`, else `127.0.0.1:11434`), or pulls one.
  - It measures the chosen model: a timed load, its share in GPU memory, and tokens/s.
  - It optionally adds a cloud tier named `cloud`, with `hard = true`.
    - The choices are the example config's Groq or OpenAI preset, with their dated prices, or any OpenAI-compatible base URL and model, whose key goes in `SLM_ROUTER_CLOUD_KEY`.
    - The key is checked with `GET {base}/models`. A 401 or 403 asks for the key again. Any other failure asks whether to save the key anyway. A model missing from the list only gets a warning.
    - The key is saved in the `.env` beside the config: written atomically, keeping its other lines, and owner-only (0600) on Unix. The key is never printed. In a terminal it is read without echo, and only its length is shown; scripted input is read as it comes.
    - With a cloud tier, the local tier gets `max_context_tokens` set to the model's context, so longer prompts move up.
    - Skipping, which is the default and also what ended input does, keeps the config local-only. Stateful `/v1/responses` requests then get 400 `stateful_requires_cloud`.
  - It writes the local tier: `first_byte_timeout_ms` covers twice the load plus an answer that fills the model's context. `supports_tools` and `supports_vision` follow the model's tools and vision capabilities, each written out (since v1.2.0; before, `supports_tools` needed both, because images followed it). For a model with the thinking capability it writes `reasoning_effort = "none"` (since v1.2.0). The bind is the first free port from 8080 to 8099 on loopback.
  - The file goes to the user config folder (`%APPDATA%\slm-router\slm-router.toml` on Windows, `$XDG_CONFIG_HOME` or `~/.config` elsewhere) unless `--path` says otherwise. The folder is created if needed.
  - An existing config is kept unless the user answers no, or `--force` is given.
  - Its last question offers to start the router. Any answer except no starts the new config in the background, as `start` does (since v1.2.0; before, it served in the foreground), then asks it one test question and returns. Ended input never starts it. The command to start it later is shown only when the user declines.
  - Re-run while the router `start` launched is running, it stops that router and keeps its port if the old bind is on loopback (since v1.2.0), so apps keep their address.
  - Run with no arguments while no config can be found, the binary starts `setup` and waits for Enter before exiting, so a double-clicked executable stays open.
- `ask TEXT [--model] [--session] [--url]` (since v1.1.0) sends one streamed chat request to a running router.
  - Since v1.4.0, when stdin is not a terminal it is read to its end and sent after `TEXT` and a blank line, or alone when `TEXT` is left out (`cat notes.md | slm-router ask "summarise this"`). It is read as UTF-8, invalid bytes replaced and a byte-order mark dropped. Blank stdin is ignored; with neither, `ask` fails before contacting a router.
  - It reaches the router at the config's `server.bind` (an any-address bind is reached on loopback), or at `--url`. It sends `ROUTER_API_KEY` when that is set, and never uses an HTTP proxy.
  - `--model` is `auto` (default), `local`, `cloud` or a tier name, sent as `slm-router/<model>`. `--session` is sent as `X-Session-Id`.
  - It prints the answer as it streams in, then `tier=… reason=… failed_over=… <secs> s` from the route headers.
  - Since v1.5.0, after a local answer it prints `Not good enough? Mark it:  slm-router label cloud --id <id>` on stderr, when the config it read sets `log.prompts_path`, has a non-local tier, and the router would have saved the prompt (not private, not over `complex_prompt_tokens`; one shared rule), and the reply carries `x-slm-router-request-id`. Not with `--url`.
  - A thinking model's hidden reasoning (`delta.reasoning` or `delta.reasoning_content`) is not printed. Instead it shows one `(thinking...)` line.
  - A stream that ends in an error event exits non-zero, after the text that arrived. An upstream that answers with one JSON body is shown as it is.
  - A non-200 reply prints `HTTP <code>: <message>` and exits non-zero.
  - When the config's address does not answer and no `--url` is given (since v1.2.0), it serves the request with a router of its own on a free loopback port, loaded as `serve` loads the config, then exits. A note on stderr says so. Each such run pays the model load, and session pins do not carry over.
- `start`, `stop` and `status` (since v1.2.0), and `restart` (since v1.5.0), run the router in the background, holding no window.
  - `start` loads the config in the foreground first, so key errors and warnings show there. It then runs `serve --warmup --config <absolute path>` detached: no console and its own process group on Windows, its own process group on Unix, working folder set to the config's folder.
  - The router's stdout and stderr go to `slm-router.out.log`, and its process id to `slm-router.pid`, both beside the config. On Windows, this process's own stdio is made non-inheritable first, so a caller capturing `start`'s output is not held open by the router.
  - `start` returns once the router answers, or fails with the tail of its output if it exits first. If the router it launched already answers, it changes nothing. It fails, starting nothing, when something else answers at the address, or when the router it launched is still loading its model (`serve` warms up before it binds, so a second router would orphan the first).
  - `stop` ends the recorded process only after checking that it is still an slm-router, because process ids get reused. On Unix that is SIGTERM, with the usual graceful shutdown; on Windows it is a hard kill. It refuses when something it did not start is answering.
  - `restart` loads the config first and fails, stopping nothing, when it does not load. It then runs `stop` (refusing, as `stop` does, when something it did not start is answering) and `start`; with nothing running it only starts.
  - `status` reports one of: running in the background, something else answering, starting, or not running. It also says when the router starts at login.
  - `start --at-login` also writes a login file that runs `<this exe> start --config <absolute path>`, and `stop --at-login` removes it. Setup offers the same, defaulting to no.
    - Windows: `slm-router.cmd` in the Startup folder, which uses `start /min`.
    - macOS: `~/Library/LaunchAgents/io.github.yashwardhan-rao.slm-router.plist`, with `RunAtLoad` and `AbandonProcessGroup`.
    - Linux and other Unix: an XDG autostart entry, `$XDG_CONFIG_HOME` or `~/.config/autostart/slm-router.desktop`, which desktop sessions run.
  - The installers stop a router `start` launched before replacing the binary, and start it again afterwards.
- Config lookup when `--config` and `ROUTER_CONFIG` are unset: `./slm-router.toml`, then the user config file. If neither exists, the command fails with a message to run `setup`.
- `--warmup` sends one tiny request to each local tier at startup, bounded by its read timeout rather than its first-byte timeout, since paying the cold load is the point. When that takes longer than the tier's first-byte timeout it prints a warning to raise `first_byte_timeout_ms`, because each later cold load would time out and fail over. Since v1.5.0 a warm-up that fails or answers 4xx/5xx is a warning too, a 404 naming `ollama pull <model>` and the `/v1` endpoint as the likely causes, and `start` prints every warning line from the router's output once it answers.

**Logging and stats**
- Append-only JSONL, one line per routed request, schema version 1. Requests rejected before routing (400 for a malformed body or a policy or route conflict, 401, 413) are answered but not logged. Fields: timestamp, request id, session id, session source, policy, target (`local` or `cloud`: whether the serving tier is local), tier (its name; additive in v0.6.0, still version 1), reason, failed-over flag, pinned flag, stream flag, returned status, outcome (ok, upstream_error, client_disconnect, stream_error), TTFB ms, total ms, prompt tokens, completion tokens, tokens-estimated flag, saved USD, and (additive, still version 1) the Rule 5 classifier score for the last user message to 3 decimals (with `routing.context_turns`, since v1.2.0, the highest score over the messages rule 5 checked), null when the classifier is disabled or the prompt is over `complex_prompt_tokens` (rule 5 never scores those).
- Saved USD is the counterfactual cloud cost for requests served locally, using optional configured cloud input/output prices per million tokens. Local cost is treated as zero (electricity and hardware ignored). Null when pricing is absent; cloud-served requests save zero.
- Metadata only. Never prompt or completion text, never keys. A write failure warns on stderr and never fails the request. No rotation in v1.
- Prompts file (since v1.2.0, opt-in). With `log.prompts_path` set, each routed request appends `{"ts", "request_id", "tier", "prompt"}` there, where `prompt` is the last user message and `tier` the tier that answered after any failover. It is written once a tier has answered (a 2xx-3xx reply or an opened stream; since v1.5.0, before which an error reply or no reply was saved against the last tier tried), so a request the client abandons before that, or that no tier answered, is not saved. It is skipped when the request is private (see **Policy**), the message is empty, or the message alone is over `complex_prompt_tokens`. It is written like the log (one append per line, failures warned on stderr), and a file it creates is owner-only (0600) on Unix.
- `label local|cloud [--id ID]` takes the newest row of the prompts file, or the one with that request id, and writes `{"prompt", "label", "request_id"}` to `slm-router.labels.jsonl` beside the config, replacing an earlier label for the same request id and keeping other lines as they are. The file is written atomically and owner-only on Unix. It prints the prompt (60 characters), its request id and tier, and the label counts, and since v1.5.0 the label it replaced when that differs (`Labelled local (was cloud)`). Without `log.prompts_path` it fails with a message saying to set it. `calibrate` reads that labels file when `--labels` is not given.
- `stats` aggregates the file: counts by target and by tier, failovers, percent local, tokens kept local, total saved, p50/p95 latency per target, with an optional `--since` window. `--watch [SECS]` (since v1.2.0) clears the terminal and redraws the summary every SECS seconds (default 2, at least 1) until Ctrl+C, re-reading the log and the `--since` window each time.
- `route` (hidden from `--help`, not part of the stable CLI) reads JSONL `{"prompt"}` rows and prints, per row, the tier, target, reason and classifier score a one-message auto request would get, and the median of 11 timings of features + `decide()` + score in microseconds. It calls no upstream and is what `scripts/routing_bench.py` measures.
- `report` renders the same aggregation as Markdown (overview, latency, reasons, tiers, errors), or as JSON with `--json`. A missing log gives a zero summary. Log lines with a `v` other than 1 are counted as skipped, never misread; a line without `v` is read as version 1.

**Verification**
- The single fast check is `cargo clippy --all-targets -- -D warnings && cargo test`. It needs no network and no Ollama.
- Files stay under 200 lines. Module split follows: schemas, routing rules, session table, upstream clients, server handlers, logging, stats, config.

## Testing Decisions

- A good test asserts external behaviour only: what the client receives, what each upstream receives, and what lands in the log. It does not assert on internal modules, struct layout or call order.
- **Primary seam:** the real axum application driven in-process over HTTP, with two fake OpenAI-compatible upstreams (local and cloud) on ephemeral ports. Fakes can be told to refuse connections, hang, return errors, stream slowly, or die mid-stream.
- **Secondary seam:** direct unit tests of the pure routing function, one or more per rule, including rule precedence and policy conflicts.
- Acceptance coverage: each routing rule; forced model and policy conflicts; local-down failover (refused, 5xx, first-byte timeout); local-only returns 503; cloud 429 passthrough; mid-stream upstream death; client disconnect cancels the upstream; stream and non-stream parity; the models endpoint; router auth and the non-loopback refusal; pin sticking, expiring, escalating and never downgrading; pin table eviction; unknown-field passthrough; client Authorization never forwarded; log line contents and absence of bodies and keys; stats totals and percentiles; missing pricing yields null; log write failure does not fail the request; invalid config fails startup.
- Timing-sensitive tests (timeouts, TTL) use short configured values or a paused tokio clock, never real sleeps of seconds.
- Shared helpers live in `tests/common/` (fake upstreams that can refuse, hang, error, stream slowly or die mid-stream, a router rig, log readers); new tests reuse them.
- A manual smoke test against real Ollama and a real cloud key is documented but is not part of the fast check.

## Stability (from 1.0.0)

From 1.0.0 the project follows semver. Within 1.x the following are stable. They may gain optional additions, but they never lose a field or change meaning without a major version. The 0.9.0 release candidates already shipped this surface:

- **HTTP:** `POST /v1/chat/completions`, `POST /v1/responses`, `GET /v1/models`, `GET /health` (since v1.4.0), `GET /api/requests?limit=N` (newest log rows first, with `id` and `model` added, and since v1.3.0 `spent_usd`; N defaults to 500 and is clamped to 1 through 5000, so 0 returns one row, and only the log's last 4 MiB is read; since v1.2.0), the reserved model ids, the `X-Session-Id` and `X-Router-Policy` headers, the `x-slm-router-tier` and `x-slm-router-reason` reply headers (since v1.1.0) and `x-slm-router-request-id` (since v1.4.0), and the OpenAI error body shape.
- **Config schema version 1:** every key documented in `slm-router.example.toml`, in both the legacy and the `[[tier]]` form. A config that declares another `version` is rejected.
- **Log schema version 1:** exactly these fields, pinned by `tests/log_schema.rs`: `v`, `ts`, `request_id`, `session_id`, `session_source`, `policy`, `target`, `tier`, `reason`, `failed_over`, `pinned`, `stream`, `status`, `outcome`, `ttfb_ms`, `total_ms`, `prompt_tokens`, `completion_tokens`, `tokens_estimated`, `saved_usd`, `classifier_score`. Reasons: `forced`, `policy`, `stateful`, `pinned`, `capability`, `context`, `complexity`, `classifier`, `default`, `local_unavailable`, `tier_unavailable`, `circuit_open`. Outcomes: `ok`, `upstream_error`, `client_disconnect`, `stream_error`. Adding a field or value bumps `v`.
- **`report --json` schema version 1:** the summary object (`v`, `requests`, `local`, `cloud`, `failovers`, `pct_local`, `tokens_kept_local`, `saved_usd`, `latency_ms.{local,cloud}.{p50,p95}`, `reasons`, `tiers`, `errors` as `[{name, count}]`, `client_disconnects`, `tokens_estimated`, `skipped_lines`; since v1.3.0 also `spent_usd`, `spent_requests`, `spent_estimated`, `spent_unpriced`, `prices_as_of`).
- **CLI:** the subcommands and flags above, except the hidden `route`, a benchmarking aid that may change or go away in any release. The `stats` text and the Markdown `report` are for people, not for parsing; scripts should use `--json`.
- **Library:** the `decide()` signature. Its input and output types may gain fields or `Reason` variants in a minor release, so build `Features` with `..Default::default()` and match `Reason` with a wildcard arm.

## Out of Scope

- Any UI inside the router binary. The separate `dashboard/` app reads `GET /api/requests`.
- ONNX classifier, semantic response cache, and Stage 3 speculative verification or quality-based escalation (post-1.0, opt-in).
- Provider-format translation (non-OpenAI-compatible APIs).
- Per-user budgets, quotas, multi-tenant auth.
- Hot config reload.
- Prometheus or other metrics endpoints.
- Embeddings, legacy completions and other OpenAI endpoints besides chat completions, responses and the models list.
- Log rotation, log shipping, persistent pins.
- Windows-service packaging, OS packages (MSI, winget, Homebrew) and published container images. A `Dockerfile` and an example systemd unit ship in the repo since v0.9.0-rc.1, and the one-line `install.ps1` / `install.sh` scripts since v1.1.0.
- A published client SDK (the importable routing function is the only library surface).
- Counting electricity or hardware cost in savings.

## Road to 1.0

- v0.6.0 generalised the two targets to N cost-ordered tiers.
- v0.9.0-rc.1 added `slm-router calibrate` (threshold tuning only; retraining stays in `scripts/train.py`), `init` and the install tooling, and `report`, and froze the schemas above.
- v0.9.0-rc.2 fixed the pre-1.0 audit findings.
- 1.0.0 froze the surface above. Ollama and the Groq preset are verified live (`tests/live_cloud.rs` and a measured eval); the OpenAI preset is documented, not live-verified.

Per-tier thresholds, speculative verification, a classifier trained on whole conversations and a semantic cache come after 1.0, and only as opt-in features. v1.2.0 added the opt-in `routing.context_turns`, which scores earlier turns one at a time with the shipped classifier.

## Further Notes

- Assumption to verify during implementation: Ollama's OpenAI-compatible endpoint ignores a per-request `keep_alive`, so the router cannot control model residency. The pin TTL is therefore a config value the user aligns with their Ollama keep-alive setting.
- The 15000 ms default for the local first-byte timeout is deliberately long: a short timeout would fire during cold model loads and send requests to cloud that should stay local.
- The reasoning-cue list and thresholds are crude by design and live in config so they can be tuned from the log data. Since v0.4.0 the Rule 5 classifier covers hard prompts that carry no cue word; the cues stay as the first, explainable path.
- Savings are a counterfactual estimate. They are only as accurate as the configured prices and the token counts, and the log flags estimated counts.
