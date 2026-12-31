# Configuration and commands

[← README](../README.md)

## Settings

`slm-router init` writes [`slm-router.example.toml`](../slm-router.example.toml) to `slm-router.toml`; every option is documented there and unknown keys are rejected at startup. The config is found by `--config`, then `ROUTER_CONFIG`, then `./slm-router.toml`, then the one `slm-router setup` writes in the user config folder.

| Key | Default | Purpose |
| :--- | :--- | :--- |
| `version` | 1 | Config schema version. Any other value is rejected. |
| `server.bind` | `127.0.0.1:8080` | Listen address. Non-loopback requires `ROUTER_API_KEY`. |
| `server.policy` | `auto` | `auto`, `local-only` or `cloud-only`. |
| `server.max_body_bytes` | 64 MiB | Largest request body. |
| `server.max_inflight_body_bytes` | 256 MiB | Request-body bytes all open requests may hold at once (each reserves its `Content-Length`, or `max_body_bytes` if it sends a body without one). Requests beyond it wait instead of failing, so a burst of huge prompts cannot exhaust memory. Must be at least `max_body_bytes`. |
| `server.request_stream_usage` | `true` | Ask for exact token usage on streamed chat requests (hidden from clients that did not ask). Turn off if an upstream rejects `stream_options`. |
| `[[tier]]` | none | A cost-ordered ladder replacing `[local]`, `[cloud]` and `[pricing]`; per-tier keys are in [More than two tiers](routing.md#more-than-two-tiers) and the example config. |
| `local.base_url`, `local.model` | required (example: Ollama `/v1`, `llama3.2`) | Local target. Local tiers never go through an HTTP proxy. |
| `local.first_byte_timeout_ms` | 15000 | Wait for the response headers (and a stream's first chunk) before failing over; keep it above a cold model load. Ollama sends a non-streamed reply's headers only when generation ends, so a non-streamed local answer must finish within it. Measured on 2026-11-28: an 800-token `llama3.2:1b` answer sent its headers at 5.79 s of 5.79 s total, and with the timeout at 2000 it returned 503 `local_unavailable`. Stream long local answers, or raise this. Large and thinking models need far more: on 2026-11-29 `qwen3.8:27b` took 19 s to cold-load on a 16 GB GPU, so with 15000 every cold request timed out mid-load, failed over, and the load was abandoned; at 120000 it served locally. Ollama unloads an idle model after its keep-alive (5 minutes by default), so each cold load must fit as well. `serve --warmup` warns when the load takes longer than this. Thinking models also spend `max_tokens` on hidden reasoning, so a small cap can return empty content. |
| `local.read_timeout_ms`, `cloud.read_timeout_ms` | 120000 | Longest silence on one read from the upstream, and how long a streaming client may stop reading. Connections also have a 10 s connect timeout and follow no redirects. |
| `local.breaker_failures`, `local.breaker_cooldown_ms` | 2, 30000 | Circuit breaker. `0` disables it. |
| `cloud.base_url`, `cloud.model`, `cloud.api_key_env` | required (example: Groq, `openai/gpt-oss-120b`, `GROQ_API_KEY`) | Cloud target; the key is read from the named variable or the `.env` beside the config, and `serve` refuses to start if it is unset or empty. `gpt-oss-120b` takes no images, so image requests routed there get Groq's 400. |
| `routing.local_supports_tools` | `false` | Skip Rule 3 for a local model that handles tools and images. |
| `routing.local_max_context_tokens` | 4096 | Match Ollama's loaded context. 512 is reserved for the reply. |
| `routing.complex_prompt_tokens` | 1500 | Rule 5 length trigger. |
| `routing.complexity_threshold` | 2 | Rule 5 keyword-cue score trigger. |
| `routing.cue_min_chars` | 0 | Minimum message length for keyword cues to count. |
| `routing.classifier_threshold` | calibrated (0.78) | Classifier trigger; any value above 1.0 disables it. |
| `routing.reasoning_cues`, `routing.hint_cues` | built-in lists | Override the keyword cues. |
| `routing.detect_secrets` | `true` | Keep an auto-routed request that holds an API key, a private key, a `NAME=secret` assignment, a JWT, a `Bearer` token, a password in a URL or a `password: ...` pair on local tiers. |
| `routing.detect_personal_data` | `false` | Also keep an auto-routed request that holds an email address or a phone number on local tiers (since 1.2.0). Addresses at `example.com`, timestamps, IP addresses, dates and same-width number lists such as `1024 2048 4096` do not count. A list shaped like a phone number, such as `256 512 1024`, still does. Since 1.5.0 payment card numbers count too (13 to 19 digits that pass the Luhn check). National ID numbers such as US SSNs, IBANs, street addresses, names, and a 10-digit phone number written without separators (it reads as a timestamp) are not detected. |
| `routing.private_cues` | `[]` | Words that keep an auto-routed request on local tiers, matched like the cues. |
| `routing.context_turns` | `0` | Rule 5 also scores this many earlier user messages, each on its own, so a follow-up like "why?" in a hard conversation stays hard without a session pin (since 1.2.0). The logged `classifier_score` is the highest score among them. |
| `routing.answer_check` | `off` | `log` asks the local model, after it has answered, whether its answer is right, and logs the result as `check_score`. `escalate` also re-asks a weak non-streamed answer on the next tier up. See [Checking local answers](#checking-local-answers). |
| `routing.answer_check_threshold` | none | With `escalate`, which needs it: a `check_score` at or above this is weak. Above 0, at most 1. |
| `pricing.input_per_mtok`, `pricing.output_per_mtok` | unset (example: 0.33, 0.71 for Groq) | Cloud prices for `saved_usd`; without them it is `null`. |
| `session.ttl_secs`, `session.max_pins` | 300, 10000 | Pin idle TTL (match `OLLAMA_KEEP_ALIVE`) and LRU bound. |
| `log.prompts_path` | unset (off) | Save each request's last user message here for `slm-router label`; see [Labelling as you go](#labelling-as-you-go). Never requests holding a secret or private cue. |
| `log.path` | `slm-router.jsonl` | Append-only, metadata-only request log. Use an absolute path, as setup does: a relative one is looked up from the folder a command runs in, while `start` uses the config's folder. The same goes for `log.prompts_path`. No built-in rotation: the file is reopened on every write, so moving it aside (logrotate without `copytruncate`, or `Move-Item` on Windows) is safe, and the next line starts a new file; `stats` then reads only the new one. `log.prompts_path` grows the same way. `stats` and `report` read the whole file, so rotate a busy log. Each line also carries `classifier_score`, the Rule 5 probability (null when the classifier is disabled or the prompt is over `complex_prompt_tokens`), for tuning `classifier_threshold` on real traffic. |

## Commands

```sh
slm-router serve [--config FILE] [--bind ADDR] [--warmup]   # run the proxy in this window
slm-router start [--config FILE] [--at-login]               # run it in the background (and at every login)
slm-router stop [--config FILE] [--at-login]                # stop it (and stop starting it at login)
slm-router restart [--config FILE]                          # stop it and start it again, e.g. after a config edit
slm-router status [--config FILE]                           # is it running (exit 3 if not), and does it start at login
slm-router ask [TEXT] [--model auto|local|cloud|TIER] [--session ID] [--url URL] [--config FILE]
                                                            # one question, plus any piped text; answers even with no router running
slm-router stats [--config FILE] [--since 24h] [--watch [SECS]]
                                                            # counts, % local, tokens kept local, cloud spend, saved USD, p50/p95,
                                                            # routing reasons, errors, client disconnects, estimated tokens;
                                                            # --watch is a live full-screen view, refreshed every SECS seconds (default 2)
slm-router report [--config FILE] [--since 24h] [--json]    # the same numbers as a Markdown report, or JSON
slm-router label local|cloud [--id REQUEST_ID] [--config FILE]  # mark the newest saved prompt (log.prompts_path)
slm-router calibrate [--labels FILE] [--config FILE] \
  [--min-local-recall 0.95 | --max-false-local 0.05]         # suggest classifier_threshold from your own labelled prompts
slm-router setup [--path FILE] [--force] [--bind ADDR]      # interactive: pick and measure the local model, write the config
slm-router init [--path slm-router.toml] [--force]          # write the documented example config

python scripts/eval.py --log slm-router.jsonl               # live routing eval against a running router
python scripts/eval.py --log slm-router.jsonl \
  --drill-base http://127.0.0.1:8081/v1 --drill-log dead.jsonl   # also time failover against a router with local down
python scripts/bench.py --skip-complex                      # v1 local latency benchmark
python scripts/eval.py --bench                              # offline routing benchmark (see docs/benchmarks.md)
slm-router route --prompts FILE [--config FILE]             # hidden, unstable: routing decision and time per prompt, for --bench
```

## Labelling as you go

Since 1.2.0. The request log holds metadata only, so it cannot supply prompts. To collect them, answer yes when setup asks, or set `prompts_path` under `[log]` (setup leaves a commented line for it) and run `slm-router restart`. It then saves each request's last user message there. It never saves requests that hold a secret or a private cue, requests no tier answered, or prompts longer than `complex_prompt_tokens`. Personal data the checks do not catch (addresses and ID numbers, and email addresses, phone numbers or card numbers unless `detect_personal_data` is on) is saved like any other prompt. When an answer is not good enough, run `slm-router label cloud`; when an answer the cloud gave would have been fine locally, run `slm-router label local`. Both label the newest saved prompt, or the one given with `--id`, and print it so you can check it is yours. The labels go to `slm-router.labels.jsonl` beside the config, which `slm-router calibrate` reads when you give no `--labels`.

## Calibrating the classifier on your own models

`calibrate` reads JSONL rows of `{"prompt": "...", "label": "local" | "cloud"}`, where `cloud` means your local model's answer was not good enough. It scores each prompt with the embedded classifier, exactly as the router logs `classifier_score`, and suggests the `classifier_threshold` with the best F1 at catching `cloud` prompts. `--min-local-recall 0.95` instead catches the most cloud prompts while keeping at least 95% of local prompts local, and `--max-false-local 0.05` keeps the most local prompts local while letting at most 5% of cloud prompts stay local. Because the suggestion optimises a target rather than keeping every local prompt local, it is far less sensitive to one noisy or mislabelled prompt than the strict rule. Before the suggestion it prints a table comparing the suggested threshold, the current one, and the strict keep-every-local-prompt threshold (the rule `scripts/train.py` uses), each with local retention, false-local rate and accuracy on your file:

```
                        threshold  local kept  false local  accuracy
suggested (best F1)         0.699       96.2%         8.2%     94.0%
current (config)            0.781       98.7%        13.7%     92.7%
strict (keep all)           0.945      100.0%        41.1%     80.1%
```

Paste the value into `[routing]`; the config is never rewritten. Build the file from prompts you actually send, labelling each by whether your local model's answer was good enough. Retraining the model itself still uses the [Python pipeline](development.md#development-and-reproducibility).

## Checking local answers

Since 1.7.0. With `answer_check = "log"` under `[routing]`, the router asks the local model, once it has answered, whether that answer is correct and complete, and logs `check_score`: the model's own probability, 0 to 1, that it is not. It only measures: routing, the client's request and the reply stay the same, and streams are covered. (One side effect on timing is under Cost.) The check goes to the tier that answered, never to the cloud. In our test `qwen3.5:4b` ranked a wrong answer above a right one 77% of the time (200 everyday prompts, 46 answered wrongly; 95% interval 69% to 84%), so read the score as a hint, not a verdict. `llama3.2:1b` could not judge its own answers at all (50% is guessing; it scored 49% to 56%).

- Checked: `/v1/chat/completions` requests with a single user message, answered by a local tier, that ended by themselves. Not checked (`check_score` is `null`): follow-ups, requests with a system prompt, tools, images, a JSON schema or `n` above 1, cut-off answers, `/v1/responses`, checks over about 1,000 tokens, and anything that finishes while another request or check is running. Many chat apps send a system prompt, so theirs are never checked.
- Cost: the model reads the question and answer again, about 3 s on 4 threads of a desktop CPU, more on a basic laptop. If you send another request meanwhile, it can wait for the check, and that wait counts toward its own `first_byte_timeout_ms`: a slow local answer sent then can time out and go to the cloud, and counts as a failure for the circuit breaker. The log line is written after the check, so `slm-router stop` or `restart` on Windows, which ends the router at once, loses the line of an answer still being checked. A failed check is only a missing score.
- The log lines are version 2: version 1 plus `check_score`. `stats` and `report` from 1.6.0 and earlier skip them.

### Sending weak answers up

Since 1.9.0, opt-in. **This is unproven: nobody has measured how often the cloud tier fixes an answer the check sends up.** Run `log` first and look at your own scores.

```toml
[routing]
answer_check = "escalate"
answer_check_threshold = 0.8   # no default
```

A checkable local answer scoring at or above the threshold is thrown away, the request is sent to the next tier up, and the client gets that reply.

- **What it costs.** A paid cloud call for each escalation, on top of the local answer. The client waits for the local answer, then the check (about 3 s on 4 desktop CPU threads for a short answer), then the higher tier.
- **Never escalated:** streamed requests (their bytes are already sent, so they are only logged), forced models, `local-only` or `cloud-only` requests, private requests (secrets, personal data with `detect_personal_data`, `private_cues`), and everything the check does not judge (see "Checked" above).
- **When anything goes wrong** (no score, the higher tier is down, slow, refuses, or its answer is cut off or empty) the client gets the local answer, with no error. A higher tier with no `first_byte_timeout_ms` can keep it waiting as long as `read_timeout_ms` (120 s by default) before that happens. Set one on the cloud tier in a `[[tier]]` config to bound it.
- **Only when nothing else is running.** As under `log`, no check starts while another request is in progress, so under steady concurrent traffic few answers are escalated.
- **What the client sees.** `x-slm-router-answer-check: kept | unchecked | escalated | escalation-failed` on requests that could have moved; an escalated reply also has the higher tier in `x-slm-router-tier` and `answer_check` in `x-slm-router-reason`.
- **Pins.** An escalated conversation stays on the higher tier for the session TTL, so its follow-ups go there too.
- **Accounting.** An escalated request is not a local saving: its `saved_usd` is 0 when the top tier answered. An unused reply from a remote tier still counts in cloud spend. `stats` and `report` add an escalations line.
- **Log.** Lines are version 3; `stats` and `report` from 1.8.0 and earlier skip them.

**Choosing the threshold.** The only everyday-prompt measurement ([research notes](https://github.com/yashwardhan-rao/SLM_Router/blob/archive/difficulty-routing/docs/experiments/difficulty-routing-research.md)) is one run on 200 prompts that `qwen3.5:4b` answered and checked itself; 46 answers were wrong by the judge's grading:

| Threshold | Sent up | Wrong answers caught | Right answers sent up |
| ---: | ---: | ---: | ---: |
| 0.2 | 85 of 200 | 33 of 46 | 52 of 154 |
| 0.5 | 43 of 200 | 22 of 46 | 21 of 154 |
| 0.8 | 17 of 200 | 12 of 46 | 5 of 154 |

A cut-off does not carry over between kinds of prompt or between models (at 0.5 it sent up 4% of the right exam answers but 36% of the right everyday ones with another local model), which is why there is no default. 0.8 is the cautious end of that table: few cloud calls, most wrong answers still missed.
