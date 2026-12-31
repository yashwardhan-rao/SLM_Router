# Routing

[← README](../README.md)

Every `/v1/chat/completions` and `/v1/responses` request goes through ordered rules; the first match wins.

```mermaid
flowchart TD
    C["Client (any OpenAI SDK)<br/>/v1/chat/completions · /v1/responses"] --> R1
    R1{"1. Forced model or policy?<br/>slm-router/local · slm-router/cloud<br/>local-only · cloud-only"}
    R1 -- forced --> T((target))
    R1 -- auto --> R2{"2. Session pinned?<br/>X-Session-Id or prompt hash"}
    R2 -- "pinned higher than<br/>rules 3-5 would pick" --> T
    R2 -- "no pin, or a rule goes higher" --> R3{"3. Images, tools, tool_choice,<br/>JSON-schema response_format?"}
    R3 -- "yes (unless local_supports_tools)" --> CL
    R3 -- no --> R4{"4. Prompt > local_max_context_tokens<br/>minus 512 reply reserve?"}
    R4 -- yes --> CL
    R4 -- no --> R5{"5. Complexity<br/>tokens > complex_prompt_tokens<br/>OR cue score ≥ complexity_threshold<br/>OR int8 classifier ≥ classifier_threshold"}
    R5 -- yes --> CL
    R5 -- "no (6. default)" --> LO
    T --> LO
    T --> CL
    LO["Local: Ollama /v1"] --> B{"Circuit breaker open, or<br/>refused / 5xx / no first byte?"}
    B -- "no" --> OK["Response relayed<br/>(streamed as received,<br/>usage chunk hidden unless requested)"]
    B -- "yes, auto policy<br/>local_unavailable · circuit_open" --> CL
    B -- "yes, forced local or local-only" --> E["503, OpenAI error body"]
    CL["Cloud: OpenAI-compatible /v1"] --> OK
    OK --> L["One metadata-only JSONL line<br/>target, reason, latency, tokens, saved_usd"]
```

## Notes on the diagram

- **Policy** is `auto`, `local-only` or `cloud-only`. Clients can narrow `auto` per request with `X-Router-Policy`; under `local-only` or `cloud-only`, a header naming the other policy is a 400 `policy_conflict`. A client can never loosen the config. A forced model that conflicts with the policy returns 400.
- **Private content** (since 1.2.0): an auto-routed request with a secret in any message or tool call (an API key, a PEM or PGP private key, a `DB_PASSWORD=...` assignment; in the middle of a sentence only when the value mixes letters and digits, as real keys do, so code such as `const TOKEN = process.env.TOKEN;` does not count; since 1.5.0 also a JWT, a `Bearer` token, a password in a URL such as `postgres://admin:s3cret99@host`, and a `password: ...`, `apiKey = '...'` or `"client_secret": "..."` pair in any case, again only when the value mixes letters and digits), or a word from `routing.private_cues`, is routed as `local-only`. It never reaches the cloud, even when local fails. A forced model (`slm-router/cloud` or a tier name) or a `cloud-only` policy is your own choice, so it is not overridden: a secret in such a request does go to the cloud. Turn the secret check off with `routing.detect_secrets = false`. Values under 8 characters are not caught, nor are passwords of letters only, except in a `DB_PASSWORD=...` line that starts with the name. Set `routing.detect_personal_data = true` to treat email addresses, phone numbers and (since 1.5.0) payment card numbers the same way.
- **Failover** happens only before the first byte reaches the client, so a reply is never spliced from two models. Failovers do not pin. There is no fallback from cloud to local. (An [escalation](#weak-local-answers) that fails keeps the local answer it already has; no new call is made.)
- **Circuit breaker:** after `breaker_failures` (2) consecutive unreachable or 5xx replies, local is skipped for `breaker_cooldown_ms` (30 s), then one probe is let through. It is per process and in memory. `GET /health` (since 1.4.0) shows each tier's breaker as `closed`, `open` or `half_open` without calling any tier, behind the same bearer key as the other routes.
- **Stateful `/v1/responses` requests** (`previous_response_id`, `conversation`, `store: true`, `background: true` or an `item_reference` input) go only to a `stateful` tier (the cloud, in the two-tier form), because Ollama ignores those fields. A private or `local-only` one gets a 400 `stateful_requires_cloud` when no local tier is stateful. See [`/v1/responses` details](apps.md#v1responses-details).

## Weak local answers

With `routing.answer_check = "escalate"` (off by default, since 1.9.0) there is one step after the diagram. When a local tier has answered a non-streamed, single-message, auto-routed request, the same tier judges the answer; a `check_score` at or above `answer_check_threshold` sends the request once to the next tier up. It never applies to forced, `local-only` or private requests, and if the higher tier cannot answer, the client gets the local answer. `decide()` is unchanged. See [Sending weak answers up](configuration.md#sending-weak-answers-up).

## More than two tiers

The diagram shows the legacy `[local]` + `[cloud]` config, which still works and behaves exactly as before. Since 0.6.0 you can also list any number of OpenAI-compatible upstreams as `[[tier]]` entries, cheapest first:

```toml
[[tier]]
name = "small"
base_url = "http://127.0.0.1:11434/v1"
model = "llama3.2:1b"
local = true
max_context_tokens = 4096

[[tier]]
name = "mid"
base_url = "https://api.groq.com/openai/v1"
model = "openai/gpt-oss-120b"
api_key_env = "GROQ_API_KEY"
supports_tools = true
supports_vision = false   # text only
input_per_mtok = 0.33
output_per_mtok = 0.71
prices_as_of = "2026-12-29"     # when you checked them; stats warns after 180 days
max_completion_tokens = 16384   # Groq's own default cuts answers off at 3072 tokens

[[tier]]
name = "top"
base_url = "https://api.openai.com/v1"
# gpt-6.2-sol is a reasoning model: clients should omit `temperature` and `top_p`, and send tool
# calls through /v1/responses rather than chat completions.
model = "gpt-6.2-sol"
api_key_env = "OPENAI_API_KEY"
# Chat Completions tool calls route to the Groq tier: this needs /v1/responses for tools, rejects temperature/top_p.
supports_tools = false
stateful = true
hard = true
input_per_mtok = 2.00
output_per_mtok = 10.00
prices_as_of = "2026-12-29"
```

- Each request goes to the cheapest tier the policy allows that passes the stateful, capability, context and Rule 5 checks. Hard prompts go to the cheapest `hard` tier.
- Capabilities are two flags. `supports_tools` covers tools, `tool_choice` and JSON-schema output; `supports_vision` covers images and files. A tier without `supports_vision` copies `supports_tools`, as before 1.2.0. So a local model with tools but no vision keeps tool calls local and sends image requests up.
- `local-only` keeps requests on `local = true` tiers. `cloud-only` keeps them off those tiers.
- Pins and failover only move up the ladder. Each tier has its own circuit breaker; set `breaker_failures = 0` to turn it off.
- `reasoning_effort` (since 1.2.0) is sent to that tier when the client sets no reasoning effort of its own: `reasoning_effort` on chat completions, `reasoning.effort` on `/v1/responses`. `"none"` turns a thinking model's thinking off. With `qwen3.5:4b` on Ollama 0.40, "what is the OSI model" took 6.8 s instead of 17.2 s, and "Say hi in 3 words" 0.2 s instead of 29 s. Setup writes `reasoning_effort = "none"` for a model that thinks. On failover, the next tier gets its own value or none, never the previous tier's. That matters because Groq's `gpt-oss-120b` rejects `"none"` with a 400. Allowed values: `none`, `minimal`, `low`, `medium`, `high`, `xhigh`. Any other value is a config error, because Ollama silently ignores a value it does not know.
- `max_completion_tokens` (since 1.2.0) is that tier's output limit, sent the same way when the client sets none (`max_output_tokens` on `/v1/responses`). Without one, Groq stops `gpt-oss-120b` at 3072 tokens, hidden thinking included, so long answers end mid-sentence. Setup's Groq preset writes 16384. It is a ceiling the provider enforces, not a length the model aims for, so short answers stay short. `slm-router ask` prints `(cut off: ...)` when an answer does reach the limit. Ollama ignores it on chat.
- A tier's 429 (rate limited) is relayed to the client by default. Set `failover_on_429 = true` on that tier to move the request up the ladder instead, e.g. a free-tier Groq key with a paid tier above it. It is logged as `tier_unavailable`, and a 429 never opens the breaker.
- `slm-router/<name>` forces a tier. The `slm-router/local` and `slm-router/cloud` aliases force the cheapest local or remote tier. A tier named `local` must set `local = true`, and one named `cloud` must not.
- Per-tier timeouts: `first_byte_timeout_ms` (default 15000 on local tiers, none on remote ones) and `read_timeout_ms` (default 120000, also how long a streaming client may stop reading). Local tiers never use an HTTP proxy.
- **What is verified live:** Ollama and the Groq tier, by the live tests and a 160-request eval (see [Benchmarks](benchmarks.md#benchmarks-and-evaluation)). The OpenAI `top` tier has never been called by these tests: its model id, prices and `/v1/responses` behaviour come from OpenAI's documentation, so check it with a small request before relying on it.
- **Spend and savings.** `stats`, `report` and the dashboard show two figures, both priced with the config's prices. The prices above are the providers' listed standard rates on 2026-12-29; check them before relying on either figure.
  - **Cloud spend** (measured, since 1.3.0): each answered cloud request's own token counts (since 1.5.0 a failed one, which has none, is not counted), as the cloud reported them, at that tier's price. A reasoning model's hidden thinking is billed and is in those counts. A reply that broke off part-way, or that the client abandoned, still counts, at the tokens logged for it. A request on a tier with no price is counted apart, not charged as $0, and the log keeps no prices, so a price you change applies to old requests too.
  - **`saved_usd`** (an estimate): the local model's token counts at the top tier's price. A reasoning cloud model would have billed more than that. In one Groq `gpt-oss-120b` call, a yes-or-no answer cost 67 completion tokens, 57 of them reasoning, and a one-line question cost 82 prompt tokens. Tokenizers and answer lengths differ too, so one request can go either way, but for a reasoning cloud model `saved_usd` most likely understates the saving. A request the top tier answers saved nothing, so an all-cloud log on one cloud tier reads $0, not n/a; n/a means no prices.
  - Neither is your bill: a free key costs $0, and cached-token discounts are not applied.
  - `prices_as_of = "YYYY-MM-DD"` on a priced tier (since 1.3.0) records when you checked its prices. `stats` and `report` show the oldest such date, warn once it is more than 180 days old, and ask for one when no priced tier has it. Setup's presets write it.
- Anthropic's OpenAI-compatible endpoint is not a supported tier yet: it rejects common client fields (any `temperature` below 1 on current models, a non-default `top_p`, `n` > 1, `json_object`) and has no `/v1/responses`. The example config explains the details.
- Each log line records the tier that answered in `tier`, and `target` still says `local` or `cloud`.

## Design choices

- **One self-contained binary, no runtime.** `cargo build --release` produces a single executable of 10 to 14 MB (Linux, Windows and macOS builds are attached to each release; the Linux one links the system glibc). No Python environment, database, UI or background service to run alongside it.
- **Routing inside the request path, with no I/O.** `decide()` is a pure function. The Rule 5 classifier is a 64 KB int8 model embedded in the binary and scores a 2 KB prompt in about 30 µs on a Ryzen 5 7500X3D. A release-mode test checks a 50 µs budget; it runs with `cargo test --release`, not in CI, whose shared runners are too noisy for a timing gate.
- **Session pinning keeps a conversation on one tier.** A pin only ever moves up the ladder, so a conversation does not drop back to a weaker model mid-way. The exception is a private message or a `local-only` header, which wins over the pin. It does not by itself make the local cache warmer: Ollama reuses a cached prompt prefix whatever the session, and the [A/B test](benchmarks.md#v1-local-benchmark) found no measurable difference. It matters when a conversation would otherwise switch models between turns.
- **No translation layer.** Ollama and the cloud both speak OpenAI-compatible `/v1`, so there is no format conversion and unknown fields pass through untouched. Chat bodies are parsed and re-serialised (top-level keys may move; the order inside messages, tools and JSON schemas is kept), `model` is rewritten to the chosen tier's model, and streamed chat requests also ask for `stream_options.include_usage`, so token counts are exact; that extra usage chunk is hidden from clients that did not ask for it. A tier with `reasoning_effort` set also gets that, when the client sends no reasoning effort of its own. Clients change only `base_url`. Note that any `model` without the `slm-router/` prefix means auto, so an app hard-coded to a cloud model name may now be answered by the local model.
