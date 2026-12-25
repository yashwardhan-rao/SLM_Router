# SLM_Router

A headless, single-binary, OpenAI-compatible proxy that sends each chat request to a local Ollama model or a cloud model, keeps each conversation on one tier, and logs every routing decision with its latency, token counts and an estimate of the cloud cost it avoided.

[![CI](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/ci.yml/badge.svg)](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/ci.yml)
[![Release](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/release.yml/badge.svg)](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/yashwardhan-rao/SLM_Router)](https://github.com/yashwardhan-rao/SLM_Router/releases/latest)
[![Rust 2024 edition](https://img.shields.io/badge/rust-2024%20edition-orange?logo=rust)](Cargo.toml)

The v1 scope is defined in [SPEC.md](SPEC.md). Development rules are in [CLAUDE.md](CLAUDE.md).

## Problem and why Rust

Developers who run a local model and also pay for a cloud model tend to send everything to the cloud, because switching by hand is tedious. They overpay for trivial requests, send sensitive prompts off-machine, and have no record of what a local model could have saved. Many popular gateways also bring a Python runtime, a UI, a database or a provider-translation layer; this project aims for none of those.

- **One self-contained binary, no runtime.** `cargo build --release` produces a single ~7.7 MB executable (Linux, Windows and macOS builds are attached to each release; the Linux one links the system glibc). No Python environment, database, UI or background service to run alongside it.
- **Routing inside the request path, with no I/O.** `decide()` is a pure function. The Rule 5 classifier is a 64 KB int8 model embedded in the binary and scores a 2 KB prompt in about 30 µs on a Ryzen 5 7500X3D. A release-mode test checks a 50 µs budget; it runs with `cargo test --release`, not in CI, whose shared runners are too noisy for a timing gate.
- **Session pinning keeps a conversation on one tier.** A pin only ever moves up the ladder, so a conversation never drops back to a weaker model mid-way. It does not by itself make the local cache warmer: Ollama reuses a cached prompt prefix whatever the session, and the [A/B below](#v1-local-benchmark) found no measurable difference. It matters when a conversation would otherwise switch models between turns.
- **No translation layer.** Ollama and the cloud both speak OpenAI-compatible `/v1`, so there is no format conversion and unknown fields pass through untouched. Chat bodies are parsed and re-serialised (so key order may change), `model` is rewritten to the chosen tier's model, and streamed chat requests also ask for `stream_options.include_usage`, so token counts are exact; that extra usage chunk is hidden from clients that did not ask for it. A tier with `reasoning_effort` set also gets that, when the client sends no reasoning effort of its own. Clients change only `base_url`. Note that any `model` the router does not recognise means auto, so an app hard-coded to a cloud model name may now be answered by the local model.

## Architecture

Every `/v1/chat/completions` and `/v1/responses` request goes through ordered rules; the first match wins.

```mermaid
flowchart TD
    C["Client (any OpenAI SDK)<br/>/v1/chat/completions · /v1/responses"] --> R1
    R1{"1. Forced model or policy?<br/>slm-router/local · slm-router/cloud<br/>local-only · cloud-only"}
    R1 -- forced --> T((target))
    R1 -- auto --> R2{"2. Session pinned?<br/>X-Session-Id or prompt hash"}
    R2 -- "pin (local→cloud only)" --> T
    R2 -- no pin --> R3{"3. Images, tools, tool_choice,<br/>JSON-schema response_format?"}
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

Notes on the diagram:

- **Policy** is `auto`, `local-only` or `cloud-only`. Clients can narrow `auto` per request with `X-Router-Policy`; under `local-only` or `cloud-only`, a header naming the other policy is a 400 `policy_conflict`. A client can never loosen the config. A forced model that conflicts with the policy returns 400.
- **Private content** (since 1.2.0): an auto-routed request with a secret in any message or tool call (an API key, a PEM or PGP private key, a `DB_PASSWORD=...` assignment; in the middle of a sentence only when the value mixes letters and digits, as real keys do, so code such as `const TOKEN = process.env.TOKEN;` does not count; since 1.5.0 also a JWT, a `Bearer` token, a password in a URL such as `postgres://admin:s3cret99@host`, and a `password: ...`, `apiKey = '...'` or `"client_secret": "..."` pair in any case, again only when the value mixes letters and digits), or a word from `routing.private_cues`, is routed as `local-only`. It never reaches the cloud, even when local fails. Turn the secret check off with `routing.detect_secrets = false`. Values under 8 characters, and passwords of letters only, are not caught. Set `routing.detect_personal_data = true` to treat email addresses, phone numbers and (since 1.5.0) payment card numbers the same way.
- **Failover** happens only before the first byte reaches the client, so a reply is never spliced from two models. Failovers do not pin. There is no fallback from cloud to local.
- **Circuit breaker:** after `breaker_failures` (2) consecutive unreachable or 5xx replies, local is skipped for `breaker_cooldown_ms` (30 s), then one probe is let through. It is per process and in memory. `GET /health` (since 1.4.0) shows each tier's breaker as `closed`, `open` or `half_open` without calling any tier, behind the same bearer key as the other routes.
- **Stateful `/v1/responses` requests** (`previous_response_id`, `conversation`, `store: true`, `background: true` or an `item_reference` input) always go to cloud, because Ollama ignores those fields. See [`/v1/responses` details](#v1responses-details).

### More than two tiers (v0.6.0)

The diagram shows the legacy `[local]` + `[cloud]` config, which still works and behaves exactly as before. You can also list any number of OpenAI-compatible upstreams as `[[tier]]` entries, cheapest first:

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
input_per_mtok = 0.15
output_per_mtok = 0.60
prices_as_of = "2026-11-28"     # when you checked them; stats warns after 180 days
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
prices_as_of = "2026-11-28"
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
- **What is verified live:** Ollama and the Groq tier, by the live tests and a 160-request eval (see [Benchmarks](#benchmarks-and-evaluation)). The OpenAI `top` tier has never been called by these tests: its model id, prices and `/v1/responses` behaviour come from OpenAI's documentation, so check it with a small request before relying on it.
- **Spend and savings.** `stats`, `report` and the dashboard show two figures, both priced with the config's prices. The prices above are the providers' listed standard rates on 2026-11-28; check them before relying on either figure.
  - **Cloud spend** (measured, since 1.3.0): each answered cloud request's own token counts (since 1.5.0 a failed one, which has none, is not counted), as the cloud reported them, at that tier's price. A reasoning model's hidden thinking is billed and is in those counts. Failed cloud requests count too, at the tokens they used (usually none). A request on a tier with no price is counted apart, not charged as $0, and the log keeps no prices, so a price you change applies to old requests too.
  - **`saved_usd`** (an estimate): the local model's token counts at the top tier's price. A reasoning cloud model would have billed more than that. In one Groq `gpt-oss-120b` call, a yes-or-no answer cost 67 completion tokens, 57 of them reasoning, and a one-line question cost 82 prompt tokens. Tokenizers and answer lengths differ too, so one request can go either way, but for a reasoning cloud model `saved_usd` most likely understates the saving. A request the top tier answers saved nothing, so an all-cloud log on one cloud tier reads $0, not n/a; n/a means no prices.
  - Neither is your bill: a free key costs $0, and cached-token discounts are not applied.
  - `prices_as_of = "YYYY-MM-DD"` on a priced tier (since 1.3.0) records when you checked its prices. `stats` and `report` show the oldest such date, warn once it is more than 180 days old, and ask for one when a priced tier has none. Setup's presets write it.
- Anthropic's OpenAI-compatible endpoint is not a supported tier yet: it rejects common client fields (any `temperature` below 1 on current models, a non-default `top_p`, `n` > 1, `json_object`) and has no `/v1/responses`. The example config explains the details.
- Each log line records the tier that answered in `tier`, and `target` still says `local` or `cloud`.

## Quickstart

**1. Install.** Run one command. It downloads the binary for your machine, checks its SHA-256, installs it for your user only (no admin rights), adds it to your PATH, and starts `slm-router setup`.

On Windows, in PowerShell 5.1 or 7:

```powershell
irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.ps1 | iex
```

On macOS (Apple silicon) or Linux (x86_64):

```sh
curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.sh | sh
```

- **Pin a release:** set `SLM_ROUTER_VERSION`, e.g. `v1.1.0`. In PowerShell, set it first with `$env:SLM_ROUTER_VERSION = 'v1.1.0'`; in sh, put it on the `sh` side of the pipe (`| SLM_ROUTER_VERSION=v1.1.0 sh`).
- **Install location:** on Windows the binary goes to `%LOCALAPPDATA%\Programs\slm-router`. Elsewhere it goes to `~/.local/bin`; set `SLM_ROUTER_INSTALL_DIR` to change that.
- **Upgrade:** run the same command again.
- **Uninstall:** see [Uninstall](#uninstall).

To install by hand instead, download `slm-router-windows-x86_64.exe`, `slm-router-linux-x86_64` or `slm-router-macos-aarch64` from the [latest release](https://github.com/yashwardhan-rao/SLM_Router/releases/latest), with its `.sha256`, and rename it to `slm-router` (`slm-router.exe` on Windows).
- **Linux and macOS:** run `chmod +x slm-router`.
- **Windows:** the binary is unsigned, so SmartScreen may block a copy downloaded in a browser. Choose "More info", then "Run anyway".
- **Older Linux:** the Linux build links the system glibc of GitHub's current Ubuntu runner, so an older distribution needs a build from source.

To build from source:

```sh
git clone https://github.com/yashwardhan-rao/SLM_Router.git
cd SLM_Router
cargo build --release          # binary at target/release/slm-router
```

**2. Set up.** The installer starts the wizard for you. To run it again later (or after a manual install), use:

```sh
slm-router setup
```

What it does:
1. Finds Ollama and says how to install or start it if it is not running.
2. Lists your installed models, or helps you download one, and you choose the one that answers locally.
3. Measures that model on your machine: how long it takes to load, how much of it fits in GPU memory, and how fast it answers. If the model will feel slow, it says so and offers to pick another.
4. Optionally adds a cloud model for hard questions: Groq, OpenAI, or any OpenAI-compatible provider. You paste the key once, and setup checks it with the provider. Press Enter to skip this and keep everything on your machine. With a cloud model, it also asks whether to save your prompts (default no), so you can mark the local answers that fall short with `slm-router label cloud`.
5. Sets the timeouts from those measurements, and picks a free port: 8080, or the next free one if another program has 8080. To choose it yourself, run `slm-router setup --bind 127.0.0.1:8090` (since 1.6.0).
6. Writes the config to your user config folder, where every command finds it from any directory: `%APPDATA%\slm-router\slm-router.toml` on Windows, `~/.config/slm-router/slm-router.toml` elsewhere. A cloud key goes in a `.env` file next to it, so there is no environment variable to set.
7. Offers to start the router now. Press Enter and it starts in the background, warms up the model and asks it one test question, so you see it work. Your prompt comes back, and the router keeps running until `slm-router stop`.
8. Offers to start it automatically every time you log in (default no).

On an upgrade, when a config already exists, setup keeps it unless you say otherwise.

- **About the key:** it stays hidden as you paste it. Setup shows only how many characters arrived.
- **On Linux and macOS:** the `.env` file is readable by you only.
- **If the variable is also set in your environment:** that value wins over the file, and setup warns you when the two differ.

To configure by hand instead, `slm-router init` writes the documented example config to `./slm-router.toml`. Edit its `[local]` and `[cloud]` models, or use the `[[tier]]` presets in it. Then set the cloud key in the variable its `api_key_env` names (e.g. `GROQ_API_KEY`), or put a `GROQ_API_KEY=...` line in a `.env` file next to the config. Secrets never go in the config itself.

**3. Run the router.** Skip this if setup already started it. To run it in the background, with no window to keep open:

```sh
slm-router start      # then: slm-router status, slm-router stop
```

It runs until you stop it, even after you close the window. Its startup messages go to `slm-router.out.log`, next to the config, and `start` repeats any warning from them, such as a local model that is not pulled or not answering. Its request log, `slm-router.jsonl`, is there too unless `log.path` says otherwise. After you edit the config, run `slm-router restart`: the router reads its config only when it starts.

To have it start every time you log in, use `slm-router start --at-login`; `slm-router stop --at-login` undoes that. It writes one small file that runs `slm-router start` at login:
- Windows: `slm-router.cmd` in your Startup folder. At login it shows a minimised window for a moment.
- macOS: a LaunchAgent in `~/Library/LaunchAgents`.
- Linux desktops: `~/.config/autostart/slm-router.desktop`. On a server without a desktop, use `contrib/slm-router.service` instead.

To run it in a window of its own instead, use `slm-router serve --warmup`; Ctrl+C stops it.

It binds the address in the config, `127.0.0.1:8080` unless setup picked another port. Binding to any non-loopback address requires `ROUTER_API_KEY`.

**4. Ask it something.** From any terminal (any shell, PowerShell 5.1 included), run the command below. If no router is running, `ask` starts one just for that question, which first loads the model, so this works even without step 3.

```sh
slm-router ask "What is the capital of France?"
```

It prints the answer, then which tier answered and why:

```
Paris.
tier=local reason=default failed_over=false 0.8 s
```

- `--model local`, `--model cloud` or `--model <tier name>` forces a tier.
- `--session ID` keeps follow-up questions on one tier.
- `--url` points it at a router other than the one in your config.
- When your prompts are saved (`log.prompts_path`) and a cloud tier exists, a local answer is followed by `Not good enough? Mark it:  slm-router label cloud --id <id>` (on stderr), which labels that exact answer for `calibrate`. Prompts the router does not save (private, or over `complex_prompt_tokens`) get no hint.
- Pipe text in to ask about it (since 1.4.0): `cat notes.md | slm-router ask "summarise this"` sends the question, a blank line, then the file. Leave the question out to send only the piped text. `ask` reads any stdin that is not a terminal to its end, so in a script whose stdin is not meant for `ask`, give it an empty one: `< /dev/null` in bash, `< NUL` in cmd, `$null | slm-router ask ...` in PowerShell. Without it, `while read -r q; do slm-router ask "$q"; done < questions.txt` asks once, with every remaining line added to the first question, and a stdin that is never closed makes `ask` wait. PowerShell 5.1 can turn non-ASCII characters in piped text into `?`; PowerShell 7 does not.

Every reply the router relays also carries an `x-slm-router-tier` header and an `x-slm-router-reason` header, so your own apps can see the same thing. Since 1.4.0 it also carries `x-slm-router-request-id`, the request's id in the log, so an app can mark the answer it got with `slm-router label local|cloud --id <id>` (with `log.prompts_path` set) instead of the newest one.

The same request with curl. In Windows PowerShell 5.1, `curl` means `Invoke-WebRequest`, so this example needs Git Bash or WSL there.

```sh
curl http://127.0.0.1:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "X-Session-Id: demo-1" \
  -d '{"model": "slm-router/auto", "messages": [{"role": "user", "content": "What is the capital of France?"}]}'
```

With the OpenAI Python SDK, change only `base_url`:

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="unused-on-loopback")
reply = client.chat.completions.create(
    model="slm-router/auto",   # or slm-router/local, slm-router/cloud; any other name means auto
    messages=[{"role": "user", "content": "Explain how CUDA warp divergence affects kernel throughput."}],
)
print(reply.model, reply.choices[0].message.content)
```

**Point your apps at it.** Each app below takes the router as an OpenAI-compatible server. Use the port in your `server.bind` (8080 here), the model `slm-router/auto` (or `slm-router/local`, `slm-router/cloud`), and your `ROUTER_API_KEY` as the key, or any text when the router has none, since some apps refuse an empty key. The field names are from each app's docs as of December 2026.

- **Open WebUI:** **Settings > Connections** (admin section), click **+**, choose **OpenAI-Compatible (Chat Completions)**, fill in **URL** `http://127.0.0.1:8080/v1` and **API Key**, then **Save**. It reads the models from `/v1/models`. If Open WebUI runs in Docker, `127.0.0.1` is the container: use `http://host.docker.internal:8080/v1` (on Linux, also run the container with `--add-host=host.docker.internal:host-gateway`). If that is refused, start the router with `--bind 0.0.0.0:8080`, which needs `ROUTER_API_KEY` set.
- **Continue** (`config.yaml`):

  ```yaml
  models:
    - name: slm-router
      provider: openai
      model: slm-router/auto
      apiBase: http://127.0.0.1:8080/v1
      apiKey: unused-on-loopback
  ```

- **Aider:** it needs the `openai/` prefix in front of the model name.

  ```sh
  export OPENAI_API_BASE=http://127.0.0.1:8080/v1   # Windows: setx OPENAI_API_BASE ..., then a new shell
  export OPENAI_API_KEY=unused-on-loopback
  aider --model openai/slm-router/auto
  ```

- **Cline:** in its settings, set **API Provider** to "OpenAI Compatible", **Base URL** to `http://127.0.0.1:8080/v1`, **API Key**, and **Model** to `slm-router/auto`.

**5. Read the log.**

```sh
slm-router stats --since 24h
slm-router stats --watch       # redraws every 2 s until Ctrl+C, like docker stats
```

For charts in a browser, see [`dashboard/`](dashboard/README.md).

### Uninstall

Run one command. It stops the router, stops it starting at login, and removes the binary. On Windows it also removes the binary's PATH entry. Then it asks whether to delete your settings folder as well, which holds the config, your cloud API key and the logs. The default is to keep it.

On Windows, in PowerShell 5.1 or 7:

```powershell
irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/uninstall.ps1 | iex
```

On macOS or Linux (if you installed with `SLM_ROUTER_INSTALL_DIR`, set it here too, as `| SLM_ROUTER_INSTALL_DIR=... sh`):

```sh
curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/uninstall.sh | sh
```

They remove 1.1.0 too. Ollama and its models are separate, so they stay.


### Docker and systemd

The [`Dockerfile`](Dockerfile) builds a small Debian image that runs `serve --bind 0.0.0.0:8080`. A non-loopback bind is refused without `ROUTER_API_KEY`, so pass it. Inside a container `127.0.0.1` is the container, so point `[local] base_url` at `http://host.docker.internal:11434/v1` and keep the log on a volume. `GET /health` needs the bearer key like every route, so a health probe sends `Authorization: Bearer $ROUTER_API_KEY`:

```sh
docker build -t slm-router .
docker run --rm -p 8080:8080 -e ROUTER_API_KEY=change-me -e GROQ_API_KEY   --add-host=host.docker.internal:host-gateway   -v "$PWD/slm-router.toml:/etc/slm-router/slm-router.toml:ro" -v slm-router-log:/var/lib/slm-router   slm-router
```

No image is published to a registry. For a Linux host, [`contrib/slm-router.service`](contrib/slm-router.service) is an example systemd unit (dynamic user, secrets from `/etc/slm-router/env`); install steps are in its header.

## Routing Benchmark

`python scripts/eval.py --bench` compares three routers on the 120 labelled prompts in `tests/fixtures/routing_bench.json`. The set has 24 prompts in each of trivia, summarization, coding, debugging and multi-step reasoning, with 12 labelled `local` and 12 `cloud` in each category.

- **Held out.** The prompts were written for this benchmark. The script refuses to run if any prompt overlaps the classifier's training corpus or the `routing_eval.json` prompts used to tune it (word-bigram Jaccard 0.5 or more); the current maximum is 0.38. `routing_eval.json` itself was not reused: its 110-prompt dev split chose the shipped threshold and model variant.
- **The real router.** SLM_Router's column comes from the compiled `--release` binary. The hidden `slm-router route` subcommand runs the shipped `features()`, `decide()` and classifier with `slm-router.example.toml`, so nothing is reimplemented in Python.

| Router | Routed local | False-local rate (95% CI) | Accuracy (95% CI) | Cost reduction vs always-cloud (raw / misroute-adjusted) | Median routing latency (µs) |
| :--- | ---: | ---: | ---: | ---: | ---: |
| Always cloud | 0.0% | 0.0% (0.0–6.0) | 50.0% (41.2–58.8) | 0.0% / 0.0% | n/a |
| Length cutoff tuned on this dataset (local if <= 118 chars) | 53.3% | 8.3% (3.6–18.1) | 95.0% (89.5–97.7) | 52.9% / 48.7% | n/a |
| Length cutoff tuned on routing_eval.json (local if <= 67 chars) | 29.2% | 0.0% (0.0–6.0) | 79.2% (71.1–85.5) | 28.8% / 28.8% | n/a |
| SLM_Router (rules + classifier) | 63.3% | 26.7% (17.1–39.0) | 86.7% (79.4–91.6) | 63.0% / 49.6% | 28.9 |

- **What the columns mean.**
  - False-local rate is the share of `cloud` prompts kept local.
  - The brackets are 95% Wilson intervals. With 60 `cloud` prompts, one misrouted prompt moves the false-local rate by 1.7 points, so the intervals are wide: the router's 26.7% could be anywhere from 17% to 39%.
  - Cost is priced at `gpt-6.2-sol`, $2.00 / $10.00 per million input / output tokens. Input tokens are the router's own estimate, and every request is assumed to produce 300 output tokens.
  - "Misroute-adjusted" charges each wrongly local prompt again at cloud price, as if it were re-asked.
  - Routing latency is the median, over prompts, of the median of 11 runs. A run covers feature extraction, the routing decision and the logged classifier score, on a Ryzen 5 7500X3D.
- **Results.**
  - The trade-off in one line: SLM_Router keeps the most traffic local (63.3%), but it also keeps 26.7% of the `cloud` prompts local, so about one hard prompt in four gets the small model's answer. The out-of-sample length cutoff keeps none local, at 79.2% accuracy against the router's 86.7%. Once misroutes are charged back, the router's saving (49.6%) is about the same as a length cutoff's.
  - The cutoff tuned on this same dataset scores higher, but its threshold was chosen on the test data. It also exploits a length gap in these prompts: 66 characters on average for `local`, 177 for `cloud`.
  - SLM_Router's weakness is short hard prompts with no cue words. Most of its 16 false-local prompts are multi-hop trivia and short logic puzzles, which puts reasoning at 62.5% accuracy and trivia at 79.2%; every other category is at 95.8% or more. Once misroutes are charged back, its saving (49.6%) is close to the in-sample cutoff's (48.7%).
- **Read with care.** 120 prompts is a small sample, and one person wrote and labelled them all. The labels are a judgement of whether a ~1B local model's answer would usually be acceptable, not judged model output. The prompts are single-turn English, and there are no tools, images or long contexts, where rules 3 and 4 would act.

### Outcome benchmark

The hand-labelled benchmark above says which prompts a person thinks are easy. The outcome benchmark labels by what happens: a prompt is `local` when the local model's own answer passes. The fixture `tests/fixtures/outcome_bench.jsonl` is a seeded sample of 400 databricks-dolly-15k prompts (50 in each of 8 categories) and 100 GSM8K test questions, split 40% dev and 60% test within each category, with any prompt that overlaps the router's training or tuning prompts (word-bigram Jaccard 0.5 or more) dropped. Attribution and licences are in `tests/fixtures/outcome_bench.LICENSE.md`. GSM8K answers are graded by exact match on the last number; Dolly answers by a judge model that sees the human reference answer. Every stage caches into `outcome_out/` and resumes where it stopped.

```sh
python scripts/outcome_bench selftest                       # offline checks, no models needed
python scripts/outcome_bench build --dolly DOLLY.jsonl --gsm8k GSM8K_TEST.jsonl   # rewrites the fixture (checks sha256)
python scripts/outcome_bench answer --name local --base http://127.0.0.1:11434/v1 --model llama3.2:1b
ANSWER_API_KEY=... python scripts/outcome_bench answer --name cloud --cloud --base URL --model MODEL
JUDGE_API_KEY=... python scripts/outcome_bench grade --name local --judge-base URL --judge-model MODEL
JUDGE_API_KEY=... python scripts/outcome_bench grade --name cloud --judge-base URL --judge-model MODEL
python scripts/outcome_bench route --config slm-router.example.toml
python scripts/outcome_bench report --split dev  --local local --cloud cloud --route slm-router.example
python scripts/outcome_bench report --split test --local local --cloud cloud --route slm-router.example
python scripts/outcome_bench labels --local local           # dev labels for `slm-router calibrate --labels`
python scripts/outcome_bench audit --name local --n 40      # rows to re-grade by hand, then:
python scripts/outcome_bench kappa --name local --human verdicts.json
```

Report on `dev` while choosing a threshold and on `test` once. The length cutoff is tuned on dev only, and `report` refuses to run when a prompt lacks a grade or a decision unless you pass `--allow-partial`.

## Benchmarks and evaluation

**What these numbers rest on.** Only the first subsection below was measured against a paid cloud provider (Groq). The other live runs use `qwen2.5-coder:7b` on Ollama as a stand-in cloud, the dollar figures use listed or placeholder prices, and the routing benchmark assumes 300 output tokens per request. They show how the router routes and what it would save at those prices, not a measured bill. Checking real cloud endpoints is a 1.0 prerequisite (see the roadmap).

### v0.9.0-rc.2: first measured bill (Groq)

One `scripts/eval.py --pace 2.5` run on 2026-11-28: `llama3.2:1b` on Ollama as local, Groq `openai/gpt-oss-120b` as cloud at its listed $0.15 / $0.60 per million tokens, 160 requests (chat and responses, plain and streamed).

| | Value |
| :--- | :--- |
| Correct: dev / holdout / live / convo | 104/110 · 36/40 · 6/6 · 4/4 |
| False cloud (easy prompt sent to cloud) | 0 |
| Hard prompts answered by the 1B model | 10, all by the `default` reason (no cue, classifier below threshold) |
| Routed local | 89 of 160 (55.6%) |
| Cloud spend, 69 answered cloud requests | $0.00699 |
| Always-cloud estimate (spend + `saved_usd`) | $0.01193 |
| Saving, raw / misroute-adjusted | $0.00495 (41.4%) / $0.00411 (34.4%) |
| Total latency p50 / p95, local · cloud | 590 / 604 ms · 670 / 786 ms |

Two cloud requests failed at Groq, and their errors were relayed unchanged, as SPEC says: the long-context `/v1/responses` stream (L2) got 429 on Groq's free-tier limit, and the strict `json_schema` request on `/v1/responses` (J2) got 400. The same schema on Chat Completions (J1) passed. An unpaced run hit 429 on 24 of 71 cloud requests, so pace an eval on a free-tier key. The dollar amounts are tiny because replies are capped at 128 tokens; the percentages are the useful part.

### Rule 5: keywords (v0.3.0) vs embedded classifier (v0.4.0)

Offline numbers come from `tests/routing_eval.rs` on the labelled prompts in `tests/fixtures/routing_eval.json`, so CI re-checks them on every push.

| | v0.3.0 (keyword cues) | v0.4.0 (cues OR classifier) |
| :--- | :--- | :--- |
| Blind holdout v3, hard prompts caught | 4 / 20 | **16 / 20** |
| Dev split, hard prompts caught | 37 / 53 | **47 / 53** (0.887)\* |
| Easy prompts sent to cloud (false cloud), every split | 0 | **0** |
| Release binary size | 7,607,808 B | 7,690,752 B (**+82,944 B**, ~82.9 KB) |
| Rule 5 scoring cost, 2 KB prompt | keyword match | **< 50 µs**, no I/O |

\* **Post-hoc override.** The dev floor was set at 0.90 before training. The shipped model reached 0.887, and the floor was lowered to 0.88 after seeing the results. That decision was made after the fact and is recorded in the test (`dev_split_meets_floors`).

Holdout v3 was written before any corpus or model existed and is never used to train or tune. Its CI gate requires the classifier to lift recall by at least 0.25 over cues alone. The classifier threshold (0.78) is calibrated on dev only: the lowest value with zero false cloud, plus 0.02.

### Live run: quality improved, savings stayed flat

One `scripts/eval.py` run on the release binary, with `llama3.2:1b` as local and `qwen2.5-coder:7b` on Ollama standing in for the cloud. Classifier-off stands in for v0.3.0 routing.

| | Classifier off | Classifier on |
| :--- | :--- | :--- |
| Correct: dev / holdout / live / convo | 94/110 · 24/40 · 6/6 · 4/4 | 104/110 · 36/40 · 6/6 · 4/4 |
| False cloud | 0 | 0 |
| Hard prompts answered by the 1B model | 32 | 10 |
| `saved_usd`, raw / misroute-adjusted | 0.169 / 0.101 | 0.120 / 0.100 |

Why the dollars did not move: most of the raw saving the keyword router appeared to make came from hard prompts wrongly kept on the 1B model. Once those misroutes are charged back at cloud price, savings are flat (0.101 vs 0.100), and 22 fewer hard prompts get a 1B answer. The gain is quality, not cost: better answers for the same spend, a strict improvement in quality per dollar. (Both columns still save against always-cloud; the offline benchmark above puts that at 49.6% after misroute charge-back.) The failover drill is unchanged: from the third request onward, a dead local fails over in about 100 to 160 ms.

### v0.5.0: exact token counts on streams

One live run of the release binary against Ollama 0.40.18 (`llama3.2:1b` local, `qwen2.5-coder:7b` standing in for cloud): 4 requests, 3 of them streamed, all with `tokens_estimated: false`. Before v0.5.0 every streamed chat request was estimated, because neither Ollama nor OpenAI send usage on a stream unless asked. Clients that did not set `include_usage` received no `choices: []` chunk. A CUDA prompt with no cue words went to cloud with `classifier_score` 0.942; "hi" scored 0.339.

### v0.9.0-rc.1: sample `slm-router report`

Smoke test of this release candidate's release-mode binary against Ollama 0.40.18: one auto request ("What is the capital of France?") and one forced to `slm-router/cloud`, with `qwen2.5-coder:7b` on Ollama standing in for the cloud and placeholder prices of $2.50 / $10.00 per million tokens. The excerpt below is `slm-router report --since 1h`; the full output adds reason and tier tables, and `report --json` gives the same numbers as JSON.

| Metric | Value |
| :--- | ---: |
| Requests | 2 (local 1, cloud 1) |
| Routed local | 50.0% |
| Failovers | 0 |
| Tokens kept local | 40 |
| Saved USD | 0.000160 |
| Tokens estimated | 0 of 2 |

| Target | p50 ms | p95 ms |
| :--- | ---: | ---: |
| local (`llama3.2:1b`) | 52 | 52 |
| cloud stand-in (`qwen2.5-coder:7b`) | 4449 | 4449 |

### v1 local benchmark

One run of `python scripts/bench.py --skip-complex` against a release build (`serve --warmup`, auto policy). Numbers are from `slm-router stats` and the request log.

| | |
| :--- | :--- |
| Hardware | Ryzen 5 7500X3D (6 cores / 12 threads), 30.9 GB RAM, Radeon RX 9070 XT, Windows 11 |
| Model | `llama3.2:1b` on Ollama 0.40.18, fully in VRAM |
| Requests | 15: 6 single prompts, a 5-turn session, 4 streamed (2 auto, 2 forced local) |
| Routing | 15 local, 0 cloud, 0 failovers; 6 session-pinned |
| Latency, local | p50 **107 ms**, p95 **1,389 ms** (total time, including generation) |
| Streamed time to first chunk | 13 to 18 ms |
| Ollama cache reuse | session follow-ups: 372 of 420 prompt tokens (89%); single prompts: 138 of 207 (67%, mostly a fixed ~20-token template prefix) |

**Pinned vs unpinned A/B.** Two 5-turn conversations on the same model, one with a fixed `X-Session-Id` and one with a new ID per turn, showed no measurable difference: both stayed fully local, `saved_usd` was $0.012882 vs $0.013017, and follow-up cache reuse was 92% vs 95%. Ollama's cache matches on the prompt prefix, not the session ID, so a pin only pays off when an unpinned conversation would switch targets mid-session, which this run did not exercise.

**Read with care.** All figures are single runs on one machine with a 1B model. This run predates v0.5.0, so its streamed token counts are partly estimated (Ollama sends no usage chunk unless asked) and flagged as such; since v0.5.0 the router asks for usage and stream counts are exact.

## Configuration and CLI

`slm-router init` writes [`slm-router.example.toml`](slm-router.example.toml) to `slm-router.toml`; every option is documented there and unknown keys are rejected at startup. The config is found by `--config`, then `ROUTER_CONFIG`, then `./slm-router.toml`, then the one `slm-router setup` writes in the user config folder.

| Key | Default | Purpose |
| :--- | :--- | :--- |
| `version` | 1 | Config schema version. Any other value is rejected. |
| `server.bind` | `127.0.0.1:8080` | Listen address. Non-loopback requires `ROUTER_API_KEY`. |
| `server.policy` | `auto` | `auto`, `local-only` or `cloud-only`. |
| `server.max_body_bytes` | 64 MiB | Largest request body. |
| `server.max_inflight_body_bytes` | 256 MiB | Request-body bytes all open requests may hold at once (each reserves its `Content-Length`, or `max_body_bytes` if it sends none). Requests beyond it wait instead of failing, so a burst of huge prompts cannot exhaust memory. Must be at least `max_body_bytes`. |
| `server.request_stream_usage` | `true` | Ask for exact token usage on streamed chat requests (hidden from clients that did not ask). Turn off if an upstream rejects `stream_options`. |
| `[[tier]]` | none | A cost-ordered ladder replacing `[local]`, `[cloud]` and `[pricing]`; per-tier keys are in [More than two tiers](#more-than-two-tiers-v060) and the example config. |
| `local.base_url`, `local.model` | required (example: Ollama `/v1`, `llama3.2`) | Local target. Local tiers never go through an HTTP proxy. |
| `local.first_byte_timeout_ms` | 15000 | Wait for the response headers (and a stream's first chunk) before failing over; keep it above a cold model load. Ollama sends a non-streamed reply's headers only when generation ends, so a non-streamed local answer must finish within it. Measured on 2026-11-28: an 800-token `llama3.2:1b` answer sent its headers at 5.79 s of 5.79 s total, and with the timeout at 2000 it returned 503 `local_unavailable`. Stream long local answers, or raise this. Large and thinking models need far more: on 2026-11-29 `qwen3.8:27b` took 19 s to cold-load on a 16 GB GPU, so with 15000 every cold request timed out mid-load, failed over, and the load was abandoned; at 120000 it served locally. Ollama unloads an idle model after its keep-alive (5 minutes by default), so each cold load must fit as well. `serve --warmup` warns when the load takes longer than this. Thinking models also spend `max_tokens` on hidden reasoning, so a small cap can return empty content. |
| `local.read_timeout_ms`, `cloud.read_timeout_ms` | 120000 | Longest silence on one read from the upstream, and how long a streaming client may stop reading. Connections also have a 10 s connect timeout and follow no redirects. |
| `local.breaker_failures`, `local.breaker_cooldown_ms` | 2, 30000 | Circuit breaker. `0` disables it. |
| `cloud.base_url`, `cloud.model`, `cloud.api_key_env` | Groq, `openai/gpt-oss-120b` (in the example config), `GROQ_API_KEY` | Cloud target; the key is read from the named variable, and `serve` refuses to start if it is unset or empty. `gpt-oss-120b` takes no images, so image requests routed there get Groq's 400. |
| `routing.local_supports_tools` | `false` | Skip Rule 3 for a local model that handles tools and images. |
| `routing.local_max_context_tokens` | 4096 | Match Ollama's loaded context. 512 is reserved for the reply. |
| `routing.complex_prompt_tokens` | 1500 | Rule 5 length trigger. |
| `routing.complexity_threshold` | 2 | Rule 5 keyword-cue score trigger. |
| `routing.cue_min_chars` | 0 | Minimum message length for keyword cues to count. |
| `routing.classifier_threshold` | calibrated (0.78) | Classifier trigger; any value above 1.0 disables it. |
| `routing.reasoning_cues`, `routing.hint_cues` | built-in lists | Override the keyword cues. |
| `routing.detect_secrets` | `true` | Keep an auto-routed request that holds an API key, a private key or a `NAME=secret` assignment on local tiers. |
| `routing.detect_personal_data` | `false` | Also keep an auto-routed request that holds an email address or a phone number on local tiers (since 1.2.0). Addresses at `example.com`, timestamps, IP addresses, dates and same-width number lists such as `1024 2048 4096` do not count. A list shaped like a phone number, such as `256 512 1024`, still does. Since 1.5.0 payment card numbers count too (13 to 19 digits that pass the Luhn check). National ID numbers such as US SSNs, IBANs, street addresses, names, and a 10-digit phone number written without separators (it reads as a timestamp) are not detected. |
| `routing.private_cues` | `[]` | Words that keep an auto-routed request on local tiers, matched like the cues. |
| `routing.context_turns` | `0` | Rule 5 also scores this many earlier user messages, each on its own, so a follow-up like "why?" in a hard conversation stays hard without a session pin (since 1.2.0). The logged `classifier_score` is the highest score among them. |
| `routing.answer_check` | `off` | `log` asks the local model, after it has answered, whether its answer is right, and logs the result as `check_score`; see [Checking local answers](#checking-local-answers). |
| `pricing.input_per_mtok`, `pricing.output_per_mtok` | unset (example: 0.15, 0.60 for Groq) | Cloud prices for `saved_usd`; without them it is `null`. |
| `session.ttl_secs`, `session.max_pins` | 300, 10000 | Pin idle TTL (match `OLLAMA_KEEP_ALIVE`) and LRU bound. |
| `log.prompts_path` | unset (off) | Save each request's last user message here for `slm-router label`; see [Labelling as you go](#configuration-and-cli). Never requests holding a secret or private cue. |
| `log.path` | `slm-router.jsonl` | Append-only, metadata-only request log. No built-in rotation: the file is reopened on every write, so moving it aside (logrotate without `copytruncate`, or `Move-Item` on Windows) is safe, and the next line starts a new file; `stats` then reads only the new one. `log.prompts_path` grows the same way. `stats` and `report` read the whole file, so rotate a busy log. Each line also carries `classifier_score`, the Rule 5 probability (null when the classifier is disabled or the prompt is over `complex_prompt_tokens`), for tuning `classifier_threshold` on real traffic. |

**Commands**

```sh
slm-router serve [--config FILE] [--bind ADDR] [--warmup]   # run the proxy in this window
slm-router start [--config FILE] [--at-login]               # run it in the background (and at every login)
slm-router stop [--config FILE] [--at-login]                # stop it (and stop starting it at login)
slm-router restart [--config FILE]                          # stop it and start it again, e.g. after a config edit
slm-router status [--config FILE]                           # is it running (exit 3 if not), and does it start at login
slm-router ask [TEXT] [--model auto|local|cloud|TIER] [--session ID] [--url URL]
                                                            # one question, plus any piped text; answers even with no router running
slm-router stats [--config FILE] [--since 24h] [--watch [SECS]]
                                                            # counts, % local, tokens kept local, cloud spend, saved USD, p50/p95,
                                                            # routing reasons, errors, client disconnects, estimated tokens;
                                                            # --watch redraws it every SECS seconds (default 2)
slm-router report [--config FILE] [--since 24h] [--json]    # the same numbers as a Markdown report, or JSON
slm-router label local|cloud [--id REQUEST_ID] [--config FILE]  # mark the newest saved prompt (log.prompts_path)
slm-router calibrate [--labels FILE] [--config FILE] \
  [--min-local-recall 0.95 | --max-false-local 0.05]         # suggest classifier_threshold from your own labelled prompts
slm-router setup [--path FILE] [--force]                    # interactive: pick and measure the local model, write the config
slm-router init [--path slm-router.toml] [--force]          # write the documented example config

python scripts/eval.py --log slm-router.jsonl               # live routing eval against a running router
python scripts/eval.py --log slm-router.jsonl \
  --drill-base http://127.0.0.1:8081/v1 --drill-log dead.jsonl   # also time failover against a router with local down
python scripts/bench.py --skip-complex                      # v1 local latency benchmark
python scripts/eval.py --bench                              # offline routing benchmark (see Routing Benchmark)
slm-router route --prompts FILE [--config FILE]             # hidden, unstable: routing decision and time per prompt, for --bench
```

**Calibrating the classifier on your own models.** `calibrate` reads JSONL rows of `{"prompt": "...", "label": "local" | "cloud"}`, where `cloud` means your local model's answer was not good enough. It scores each prompt with the embedded classifier, exactly as the router logs `classifier_score`, and suggests the `classifier_threshold` with the best F1 at catching `cloud` prompts. `--min-local-recall 0.95` instead catches the most cloud prompts while keeping at least 95% of local prompts local, and `--max-false-local 0.05` keeps the most local prompts local while letting at most 5% of cloud prompts stay local. Because the suggestion optimises a target rather than keeping every local prompt local, it is far less sensitive to one noisy or mislabelled prompt than the strict rule. Before the suggestion it prints a table comparing the suggested threshold, the current one, and the strict keep-every-local-prompt threshold (the rule `scripts/train.py` uses), each with local retention, false-local rate and accuracy on your file:

```
                        threshold  local kept  false local  accuracy
suggested (best F1)         0.699       96.2%         8.2%     94.0%
current                     0.781       98.7%        13.7%     92.7%
strict (keep all)           0.945      100.0%        41.1%     80.1%
```

Paste the value into `[routing]`; the config is never rewritten. Build the file from prompts you actually send, labelling each by whether your local model's answer was good enough. Retraining the model itself still uses the Python pipeline below.

<a id="checking-local-answers"></a>**Checking local answers.** With `answer_check = "log"` under `[routing]`, the router asks the local model, once it has answered, whether that answer is correct and complete, and logs `check_score`: the model's own probability, 0 to 1, that it is not. It only measures: routing, the client's request and the reply stay the same, and streams are covered. (One side effect on timing is under Cost.) The check goes to the tier that answered, never to the cloud. In our test `qwen3.5:4b` ranked a wrong answer above a right one 77% of the time (200 everyday prompts, 46 answered wrongly; 95% interval 69% to 84%), so read the score as a hint, not a verdict. `llama3.2:1b` could not judge its own answers at all (50% is guessing; it scored 49% to 56%).

- Checked: `/v1/chat/completions` requests with a single user message, answered by a local tier, that ended by themselves. Not checked (`check_score` is `null`): follow-ups, requests with a system prompt, tools, images, a JSON schema or `n` above 1, cut-off answers, `/v1/responses`, checks over about 1,000 tokens, and anything that finishes while another request or check is running. Many chat apps send a system prompt, so theirs are never checked.
- Cost: the model reads the question and answer again, about 3 s on 4 threads of a desktop CPU, more on a basic laptop. If you send another request meanwhile, it can wait for the check, and that wait counts toward its own `first_byte_timeout_ms`: a slow local answer sent then can time out and go to the cloud, and counts as a failure for the circuit breaker. The log line is written after the check, so `slm-router stop` or `restart` on Windows, which ends the router at once, loses the line of an answer still being checked. A failed check is only a missing score.
- The log lines are version 2: version 1 plus `check_score`. `stats` and `report` from before this release skip them.

**Labelling as you go (since 1.2.0).** The request log holds metadata only, so it cannot supply prompts. To collect them, answer yes when setup asks, or set `prompts_path` under `[log]` (setup leaves a commented line for it) and run `slm-router restart`. It then saves each request's last user message there. It never saves requests that hold a secret or a private cue, requests no tier answered, or prompts longer than `complex_prompt_tokens`. Personal data the checks do not catch (addresses and ID numbers, and email addresses, phone numbers or card numbers unless `detect_personal_data` is on) is saved like any other prompt. When an answer is not good enough, run `slm-router label cloud`; when an answer the cloud gave would have been fine locally, run `slm-router label local`. Both label the newest saved prompt, or the one given with `--id`, and print it so you can check it is yours. The labels go to `slm-router.labels.jsonl` beside the config, which `slm-router calibrate` reads when you give no `--labels`.

**Request headers:** `X-Session-Id` (explicit session for pinning), `X-Router-Policy` (narrow an `auto` config for one request; naming the other policy under `local-only` or `cloud-only` is a 400 `policy_conflict`), `Authorization: Bearer $ROUTER_API_KEY` (when set). The client's `Authorization` header is never forwarded upstream.

**Endpoints:** `POST /v1/chat/completions`, `POST /v1/responses` (streaming and non-streaming), `GET /v1/models` (lists `slm-router/auto`, the `slm-router/local` and `slm-router/cloud` aliases that resolve, and every tier name). Any other path is a 404 `unknown_url`, and a wrong method a 405 `method_not_allowed`, both with an OpenAI error body. A missing or wrong bearer token is a 401 `invalid_api_key`, and a chat message whose role is not `system`, `developer`, `user`, `assistant`, `tool` or `function` is a 400 `invalid_value` (since 1.6.0; it used to be forwarded). Ollama ignores `n` and returns one choice, so `n` > 1 works only on a cloud tier. The router speaks to servers and CLIs, not browsers: it sends no CORS headers, so a web page cannot call it directly.

### `/v1/responses` details

- The body is forwarded as received (not re-serialised); only `model` is rewritten. Routing, pinning, failover and logging work as for chat. Usage comes from `usage.input_tokens` / `output_tokens`, or from the `response.completed` event when streaming.
- Stateful requests always go to cloud. Forced local or `local-only` returns 400 `stateful_requires_cloud`. A `null` or `false` value is not stateful.
- The `[local]` + `[cloud]` form counts the cloud as stateful, but Groq is not: it rejects `store` with a 400, so with the example config stateful requests fail there. For chains, use the `[[tier]]` form with a stateful tier such as the OpenAI preset.
- Stateful chains must start on cloud. If the first turn was served locally and a later turn sends its `previous_response_id`, the cloud's own error (usually 404) is relayed unchanged. Once a session reaches cloud, its pin keeps it there.
- An upstream without `/v1/responses` (404 or 405 without an OpenAI error body) yields 501 `responses_unsupported`, which never triggers failover.
- A stream that breaks mid-way ends with an `event: error` frame, code `stream_interrupted`.
- `GET` and `DELETE /v1/responses/{id}` are not proxied.

Full behaviour, including token estimation, the classifier's feature spec and its binary format, is in [SPEC.md](SPEC.md).

## Development and reproducibility

**The fast check.** Runs offline in seconds: tests drive the real axum app against in-process fake upstreams, with no network and no Ollama. CI runs the same steps plus `cargo fmt --check`.

```sh
cargo clippy --all-targets -- -D warnings && cargo test
```

**Release-mode tests.** The < 50 µs classifier latency budget is only compiled with optimisations on:

```sh
cargo test --release
```

**Live cloud tests.** `tests/live_cloud.rs` boots the real binary with local Ollama as tier 1 and a real cloud provider as tier 2. It checks five cases: a local auto request, a forced-cloud request, a cloud stream (intact SSE, usage chunk hidden, exact token counts in the log), tool calling with a round trip, and failover from a dead local port. The tests are `#[ignore]`, so the fast check never runs them. They need `GROQ_API_KEY` or `OPENAI_API_KEY`, and spend a few cents at most:

```sh
cargo test --test live_cloud -- --ignored --test-threads=1 --nocapture
```

Last run: all five passed on 2026-12-02 against Groq `openai/gpt-oss-120b` and Ollama `llama3.2:1b` (the 1.2.0 branch, 14.3 s). OpenAI `gpt-6-luna` has not had a recorded run.

**Reproduce the Rule 5 model.** Prompts and judge labels are tracked in `data/`; the scripts are standard-library Python.

```sh
python scripts/train.py      # rewrites assets/rule5.bin and tests/fixtures/classifier_parity.json
cargo test                   # parity fixtures check that Rust and Python featurize and score identically
git diff --stat assets/ tests/fixtures/   # compare with the shipped model
```

Training is seeded L2 logistic regression over hashed word and character n-grams, with sparse weights quantised to int8. Rebuilding the corpus from scratch needs Ollama and a judge model:

```sh
python scripts/judge.py --calibrate                       # check judge agreement with hand labels first
python scripts/corpus.py generate --pairs 750             # easy/hard pairs across 24 domains
python scripts/corpus.py answer                           # llama3.2:1b answers (cache, untracked)
python scripts/corpus.py label --judge-base URL --judge-model M
```

The shipped corpus has 1,808 synthetic prompts generated by `gemini-3.5-flash-lite`. Each is labelled by whether `llama3.2:1b`'s own answer passed the same Gemini model acting as judge; the judge agreed with the hand labels on 29 of 30 dev prompts. One model both wrote the prompts and judged the answers, and the agreement check is 30 prompts, so treat the labels as a reasonable proxy rather than ground truth. Generated prompts that overlap any eval fixture prompt (word-bigram Jaccard ≥ 0.5) are dropped.

**Conventions.** Every source file stays under 200 lines. Commits follow Conventional Commits. See [CLAUDE.md](CLAUDE.md).

## Project structure

```
src/
  main.rs, cli.rs        serve, ask, start, stop, status, stats, report, label, calibrate, route, setup and init
  serve.rs, ask.rs       the foreground server, and `ask` (streaming, or with a router of its own; ask/shown.rs prints the answer)
  background/, login.rs  start/stop/status in the background; the file that starts it at login
  dotenv.rs              keys from the .env next to the config; the environment wins
  setup/                 the setup wizard: Ollama model list and pull, measuring the model, the config it writes
  route.rs               offline routing decisions for benchmarks
  calibrate/, init.rs    classifier_threshold from labelled prompts; example config writer
  label.rs               `label`: saved prompts (log.prompts_path) into the labels file calibrate reads
  privacy/               secrets, private cues and (opt-in) personal data that keep an auto request on local tiers
  config/                typed, validated TOML config; [[tier]] ladder and legacy desugar
  schema.rs, errors.rs   request types and OpenAI-style errors
  routing/               pure decide(): tier ladder, policy, rules, complexity cues, classifier
  session/               in-memory pin table with TTL and LRU eviction
  app/                   axum handlers: chat, responses, dispatch (route, pin, relay), target (upstream calls and failover), check (the answer check), SSE relay, log guard, telemetry
  upstream.rs, circuit.rs  per-tier upstream HTTP clients and circuit breakers
  warmup.rs              serve --warmup, and its warning when a cold load outlasts first_byte_timeout_ms
  tokens.rs              symbol-density token estimate
  logging.rs, stats/     JSONL log; one summary rendered as stats text, Markdown report or JSON
scripts/                 corpus.py, judge.py, train.py, features.py, eval.py, routing_bench.py, bench.py, outcome_bench/ (outcome-labelled benchmark)
assets/rule5.bin         embedded classifier (65,574 bytes)
data/                    rule5_prompts.jsonl, rule5_labels.jsonl
tests/                   integration tests against fake upstreams, eval and parity fixtures
Dockerfile, contrib/     container image and example systemd unit
install.ps1, install.sh  one-line installers, attached to each release
uninstall.ps1, .sh       their undo, attached the same way
dashboard/               separate React app that charts GET /api/requests
```

## Roadmap

Completed work is ticked below. The full release history is in [CHANGELOG.md](CHANGELOG.md).

- [x] Pure routing core (`decide()`) with unit tests
- [x] axum gateway: `/v1/chat/completions` (streaming and non-streaming), `/v1/models`
- [x] Session pinning and policy
- [x] Upstream clients, streaming, failover
- [x] JSONL logging and `stats` CLI
- [x] v0.2.0: `/v1/responses` passthrough (streaming, stateful-to-cloud routing)
- [x] v0.3.0: density token estimate, Rule 5 scoring, reply reserve, local circuit breaker
- [x] v0.4.0: embedded Rule 5 classifier trained on judged synthetic prompts
- [x] v0.5.0: exact streaming token counts, `classifier_score` in the log, `stats` by reason and outcome
- [x] v0.6.0: N tiers, `[[tier]]` config, failover and pins up the ladder, `tier` in the log
- [x] v0.9.0-rc.1: `slm-router calibrate`, `init` with `[[tier]]` presets, `report`, config `version`, frozen log and `report --json` schemas, macOS build, Dockerfile, systemd unit
- [x] v0.9.0-rc.2: pre-1.0 audit fixes (policy conflicts, proxy-free local tiers, per-tier read timeouts, graceful shutdown), `cargo audit` and Docker build in CI
- [x] v1.0.0: the stable release: Ollama and Groq verified live, a measured bill, a shared request-body memory budget; semver from here on
- [x] v1.1.0: easy install: one-line installers, a setup wizard that measures your local model, an optional cloud step with the key in `.env`, `slm-router ask`, and route headers on every reply

**What 1.0 is.** One binary. Point your OpenAI SDK at it. It answers easy prompts with your local model, sends hard ones to the cheapest cloud model that can handle them, keeps every prompt on your machine when a `local-only` policy is set (by config or per request), and shows what it saved against an always-cloud baseline. In `auto` mode routing is by difficulty. Since 1.2.0 it also keeps requests that hold a secret, or a word you list in `private_cues`, on your machine. With `routing.detect_personal_data` on, email addresses and phone numbers count too. Names are not detected, so use `local-only` for anything sensitive beyond that.

| Version | Theme | Main items |
| :--- | :--- | :--- |
| v0.5.0 | Trustworthy numbers | exact streaming usage (`include_usage`, with the usage chunk stripped when the client did not ask for it), per-reason `stats`, classifier score in the log |
| v0.6.0 | N tiers | any number of OpenAI-compatible targets with price and capabilities; `decide()` picks the cheapest tier predicted to succeed; failover and pins move up the ladder only |
| v0.9.0-rc.1 | Calibrate and adoption | `slm-router calibrate` tunes the classifier threshold on your own labelled prompts (retraining stays in Python; per-tier thresholds deferred past 1.0); `init` with `[[tier]]` presets; `report` (Markdown or `--json`); versioned config and log schemas; macOS build, Dockerfile, example systemd unit |
| v1.0.0 | Stable | the same surface, with Ollama and Groq verified live (the OpenAI preset is documented, not live-verified); semver from here on; the stable surface is listed in [SPEC.md](SPEC.md#stability-from-100) |

Post-1.0, opt-in only: speculative verification (try a cheap tier, escalate on a weak answer), a classifier trained on whole conversations (1.2.0's `routing.context_turns` scores earlier turns one at a time), a semantic cache.

Not planned at any stage: a UI built into the router binary (the web dashboard is the separate `dashboard/` app, which reads `GET /api/requests`), provider translation, multi-tenant auth and quotas, Prometheus endpoints, built-in log rotation.

## Contributors

| Name | Role / Focus |
| :--- | :--- |
| [@Yashwardhan-rao](https://github.com/Yashwardhan-rao) | Routing core and classifier, gateway, streaming and failover, evaluation, benchmarks and documentation |

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option. Unless you state otherwise, any contribution you submit for inclusion in this project is dual licensed the same way, with no additional terms or conditions.
