# Changelog

Notable changes to SLM_Router. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/). From 1.0.0 on, the surface listed under Stability in [SPEC.md](SPEC.md) only changes in a major version; before 1.0.0 a minor version could change defaults or config.

## [Unreleased]

## [1.8.1] - 2027-01-02

More secrets stay off the cloud, and stalled uploads no longer freeze the router.

### Security
- More secrets keep a request off the cloud:
  - One glued to an escape: after a literal `\n`, a terminal colour code or a `%3D`, or in escaped JSON inside a log line or tool output. The same goes for `private_cues` and personal data.
  - A password with a `$` in it, such as `DB_PASSWORD=Zx8mQ2vT$9k`. One that starts with `$` still reads as a shell variable.
  - One in a tool definition, an output schema, `metadata`, a prompt variable or any other field. Only messages and tool calls were checked. The login of a remote MCP tool is exempt, because the provider needs it.

### Fixed
- A few stalled uploads no longer freeze the router. Four clients that announced a large body and went silent blocked every route, `/health` included, until one hung up. Routes without a body no longer wait for the body budget, and an upload that sends nothing for 10 seconds gets a 408.
- A chunked request holds only its real size of the body budget while it waits for an answer, instead of `max_body_bytes`. Four small ones on a slow model blocked everything else.
- A stream whose upstream dies in the middle of an event no longer sends the half event, whose broken JSON hid the error that follows it.
- A client that pauses a stream for longer than `read_timeout_ms` and reads on now gets an error event. The answer used to stop short as if it were complete.
- Running `setup` again and pressing Enter at the cloud menu keeps your cloud tiers instead of dropping them, and the old config is saved as `slm-router.toml.bak`.
- `stop` and `status` work when the config no longer loads. `restart` checks that a new port is free before it stops the running router.
- `slm-router stats | head` and other closed pipes no longer end in a panic.
- `ask --url` says when `http://` or `https://` is missing, instead of "builder error".
- A half-written last log line no longer swallows the next record.
- Requests with audio or the older `functions` field go to a tier that supports them (audio counts under `supports_vision`), and a stored `prompt` on `/v1/responses` goes to a `stateful` tier and needs no `input`.

## [1.8.0] - 2026-12-29

Secrets inside tool calls stay local, and `stats --watch` is a full-screen live view.

### Added
- `stats --watch` in a terminal is a full-screen view: a flow diagram of where requests went and why, each request's response time from first word to last, and the latest requests with their waiting and answering time. It follows the window's size, says whether the router is running, and closes with `q`, Esc or Ctrl+C. It obeys `NO_COLOR`. Into a file or pipe it still writes plain text, and plain `stats`, `report` and `report --json` are unchanged. This adds the `ratatui` library, about 0.4 MB.

### Security
- Secrets in tool traffic now keep a request off the cloud, as the docs promised. The check read a tool call's arguments as raw JSON text, where a line break is the two characters `\n` that hid the secret after it, so a tool call writing `A=1`, then `DB_PASSWORD=...` on the next line, could go to the cloud. It also skipped custom tool calls, the older `function_call`, `prediction`, and on `/v1/responses` every item type but plain function calls (shell output, custom tools, patches). It now reads every string in the messages, decoded, and still ignores ids, inline files and attachment links.
- With `routing.detect_personal_data` on, a card number followed by its expiry date or security code counts, and so does an email address or phone number followed by a colon.

### Fixed
- Nested JSON keys reach the upstream in the order the client sent them. They were sorted alphabetically, so a JSON schema with `reasoning` before `answer` made the model write the answer first.
- `start` prints config warnings, such as `[routing]` keys that `[[tier]]` ignores. They only reached `slm-router.out.log`.
- A request with no body, such as `GET /health`, no longer reserves `max_body_bytes` of the body budget, so it does not wait behind large prompts.
- Chat file parts (`"type": "file"`) need a tier with `supports_vision`, as the docs say and as `/v1/responses` files already did.
- Two apps that differ only in their `developer` prompt no longer share a session pin.
- Setup asks its last question before it stops a running router, so cancelling there leaves the router up, and it asks again for a provider URL without `http://` or `https://`.
- A `.env` or labels file saved by Windows PowerShell 5.1 as UTF-8 loads. Its hidden first character made the first key or label unreadable.
- Config errors name the file, an empty `ROUTER_CONFIG` counts as unset, and `init --path` no longer says other commands will use a file they would not find.
- `stats` says no cloud request was answered, instead of "not priced", when all of them failed. `report --since` says the window is empty, instead of that nothing was ever logged.
- `install.sh` checks that the new binary runs before it replaces the old one.
- The Groq preset has Groq's current price for `gpt-oss-120b`, $0.33 in and $0.71 out per million tokens, up from $0.15 and $0.60. If your config has the old price, change `input_per_mtok`, `output_per_mtok` and `prices_as_of` in it and run `slm-router restart`: spend is repriced at once, `saved_usd` from then on.
- Dashboard: tiers between local and the top one show their savings, a router that hangs reads as unreachable, a demo CSV is named as one, and small coloured text meets 4.5:1 contrast.
- Many corrections in the docs, among them the endpoint list, what a session pin does, how to reach the router from Open WebUI in Docker, and Ollama from Docker on Linux.

## [1.7.0] - 2026-12-26

An opt-in check that logs how likely each local answer is to be wrong.

### Added
- `answer_check = "log"` under `[routing]` (off by default) asks the local model, after it has answered, whether its answer is right, and logs the result as `check_score`, 0 to 1, higher meaning more likely wrong. Routing, requests and replies do not change; it is there to show how often local answers fall short on your own traffic. Only single-message chat requests without a system prompt, tools or images are checked. While it is on, log lines are schema version 2 (version 1 plus `check_score`), which `stats` and `report` from 1.6.0 and earlier skip.

### Changed
- The README is a short overview with a quickstart. Its detail moved to guides in `docs/`: install, apps and API, routing, configuration, benchmarks and development.

## [1.6.0] - 2026-12-25

Errors that match OpenAI for unknown models and roles, a `status` that scripts can test, and a `setup` that takes the port.

### Added
- `slm-router setup --bind 127.0.0.1:8090` writes the address you choose instead of the first free port from 8080. It must be a loopback IP and port, checked before the first question, and setup stops with an error when that port is taken rather than moving to another.

### Changed
- `slm-router status` exits 3 when the router is not running, the code LSB init scripts use, so a script can test it; running, starting or something else answering still exit 0. It always exited 0. `stop` with nothing running still exits 0.
- A chat message with a role OpenAI does not have (anything but `system`, `developer`, `user`, `assistant`, `tool` and `function`) is a 400 `invalid_value` before routing, as OpenAI answers. It used to be forwarded, and Ollama answered it while other tiers rejected it.
- An unknown `slm-router/<name>` model is a 404 `model_not_found`, the status OpenAI returns for a model that does not exist; it was a 400 with the same code and body.

## [1.5.0] - 2026-12-24

`restart`, clearer failures for new users and API clients, more secrets kept local, and a dashboard that says when its figures are not the router's.

### Added
- `slm-router restart` stops the background router and starts it again, to pick up a config edit (the router has no hot reload). It loads the config first, so a broken edit leaves the running router alone; with no router running it just starts one.
- `setup` asks whether to save your prompts when you add a cloud model (default no), instead of leaving a commented `prompts_path` line nobody reads. Labels only tune the local/cloud split, so without a cloud model it does not ask.
- `ask` follows a local answer with the command that labels it, `slm-router label cloud --id <id>`, on stderr, when prompts are saved, a cloud tier exists, and the router saved this prompt (not private, not too long). It uses the request id from 1.4.0's header, so it labels that answer even when other apps use the router.
- The dashboard shows each tier's circuit breaker under the page title, from `GET /health`: not skipped (breaker closed; `/health` never contacts a tier, so this is not a reachability check), skipped (breaker open), or one request tries it again (half open). It shows nothing in demo mode or for a router without `/health`, rather than a state no router reported.

### Fixed
- `start` repeats the background router's warnings. A local model that is not pulled, or a local tier that does not answer, used to show only in `slm-router.out.log`, while `start` said "Started" and every request quietly went to the cloud. A failed or 4xx/5xx warm-up is now a warning, and a 404 names `ollama pull <model>`.
- A `base_url` without `http://` or `https://` is rejected when the config loads; it used to start fine and fail every request as unreachable.
- Unknown paths and wrong methods get an OpenAI error body (404 `unknown_url`, 405 `method_not_allowed`) instead of an empty one, so SDKs show a message. A 401 carries code `invalid_api_key`, `/v1/models` entries carry `created`, which strict typed clients require, and `model_not_found` points at `GET /v1/models`.
- More secrets stay local: PGP private keys, JWTs, `Bearer` tokens, passwords in URLs (`postgres://admin:s3cret99@host`), and `password: ...`, `apiKey = '...'` or `"client_secret": "..."` in any case or quoting, each only when the value mixes letters and digits, as real secrets do. Before, only provider-prefixed keys, PEM keys and upper-case `NAME=value` assignments counted, so all of these went to the cloud with a hard prompt. With `routing.detect_personal_data` on, payment card numbers (Luhn-checked) count as personal data. None of the 2,308 prompts in the classifier and benchmark corpora is flagged.
- Cloud spend no longer counts failed cloud requests (`upstream_error`) in its "N requests": they carry no tokens, so seven failures against a dead tier read as seven priced requests at $0. `GET /api/requests` gives them `spent_usd: null`, so the dashboard agrees.
- Prompts are saved (`log.prompts_path`) only for requests a tier answered. A request every tier failed was saved too, so `label`, which takes the newest saved prompt, could mark a prompt that never got an answer, and `calibrate` learned from it.
- `label` says when it replaced a different label (`Labelled local (was cloud)`), `calibrate` explains its columns and says to paste the value under `[routing]` and restart, and `report` repeats `stats`'s stale-price warning beside the prices' date. A `prices_as_of` in the future is a config error, since it would hide that warning.
- `stats` with no log names the file it looked for, so a typo in `log.path` does not look like a fresh install, and `stats --watch` into a file or pipe writes plain frames without screen-clearing codes.
- The README says what personal data is not detected (national ID numbers, IBANs, addresses, names) and that saved prompts can hold it, and setup's prompt-saving question says so too; that `/health` needs the bearer key in a Docker health probe; that Ollama ignores `n`; and how to rotate the log on Windows.
- A bad `bind` says what it needs (an IP address and port), and `init` points at `slm-router start` and says that commands run in that folder now use the file it wrote.
- The dashboard says when its figures are not the router's: a demo-data banner naming why no router answered, an error panel in place of the KPIs (with the `ROUTER_API_KEY` hint on a 401), an empty-log message, "Paused" while paused, and dimmed figures once the router stops answering. The request drawer is a dialog that takes and returns focus, controls have accessible names and state, muted text meets 4.5:1 contrast, durations use one format, and the CSV has no float noise in money columns.

## [1.4.0] - 2026-12-21

A request id on every reply, `GET /health`, piped input for `ask`, and client recipes.

### Added
- Every reply the router relays carries `x-slm-router-request-id`, the request's `request_id` in the log, beside `x-slm-router-tier` and `x-slm-router-reason`. With `log.prompts_path` set, an app can pass it to `slm-router label local|cloud --id` to mark the answer it got, instead of the newest saved prompt.
- `GET /health` returns `{"status": "ok", "tiers": [...]}` with each tier's circuit breaker as `closed`, `open` or `half_open`, for monitoring scripts. It calls no tier, so it answers while Ollama is down, and reading it never uses up the breaker's recovery probe. It needs the bearer key, like every other route, so a probe must send it (the Docker image has no curl, so it ships no `HEALTHCHECK`).
- `slm-router ask` reads text piped in on stdin: `cat notes.md | slm-router ask "summarise this"` sends the question, a blank line and the file, and without a question it sends the piped text alone. It reads any stdin that is not a terminal, so a script loop that feeds its own stdin, such as `while read`, must give `ask` an empty one (`< /dev/null`, or `$null |` in PowerShell); the README shows how.
- The README shows how to point Open WebUI, Continue, Aider and Cline at the router.

### Fixed
- The dashboard's figures now print as `slm-router stats` prints them: money to six decimals everywhere (at four, a real saving showed as `$0.0000`), and the local share and error rates to one decimal. Long values shrink to fit their card.
- The dashboard's requests-over-time chart has a real time axis: one column per minute, 5 or 15 minutes, hour, 6 hours or day, with empty periods shown. It used to keep only the 16 most recent minutes that had requests, side by side, so a two-day gap looked like one minute and rows from two days repeated the same labels. Times on other days carry their date in the table and the request detail too.
- The dashboard's routing reasons are labelled bars instead of a donut that named only the top four and coloured `forced` and `policy`, and `circuit_open` and `local_unavailable`, the same. Reason pills use dark text, so `default` is readable.
- The dashboard no longer shows "(prompt not logged)" on every row: the log has no prompt text even when `log.prompts_path` is set, so the prompt column is left out. It says which rows its figures cover (the newest 500, as `GET /api/requests` serves them), notes the Requests table's 150-row limit, says "No requests yet" when there are none, and shows no demo rows while it waits for the router's first answer.
- The dashboard's Settings page keeps the line breaks in its setup commands, shows log field names in their real lower case, lists `status` and not `spent_usd` (which `/api/requests` adds) as log fields, and lists every routing reason, the three failover ones included, in the order the router applies them. Tiers keep one order (local first, then by name) in the charts, the Models cards and the filter, instead of swapping places whenever the newest request came from another tier. Wide cards span the full width on narrow screens, and switching pages starts at the top.

## [1.3.0] - 2026-12-19

Measured cloud spend beside the `saved_usd` estimate, and dated prices.

### Added
- `stats`, `report` and the dashboard show measured cloud spend beside the `saved_usd` estimate: each cloud request's own token counts, as the cloud reported them, at its tier's price in the config. On Groq that includes `gpt-oss-120b`'s hidden reasoning, which `saved_usd` cannot see: one yes-or-no answer cost 67 completion tokens, 57 of them reasoning. Requests on a tier with no price, and requests whose tokens are estimated, are counted apart. `report --json` gains `spent_usd`, `spent_requests`, `spent_estimated` and `spent_unpriced`, and `GET /api/requests` gains a `spent_usd` per row. The log format does not change: spend is priced when you read it, with the config you read it with.

- `prices_as_of = "YYYY-MM-DD"` on a `[[tier]]` records when its prices were checked. `stats` and `report` show the oldest date among the priced tiers and warn once it is more than 180 days old, because listed prices change and both money figures use them. `report --json` gains `prices_as_of`. Setup's Groq and OpenAI presets write `2026-11-28`, the day their prices were taken from the providers' pages. A date that is not a real calendar date is a config error.

### Changed
- `stats` and `report` label `saved_usd` an estimate, since it prices the local model's tokens, not what the cloud would have billed.

### Fixed
- A `NAME=secret` assignment in the middle of a line, such as "analyze this config: AWS_SECRET_ACCESS_KEY=...", now keeps the request local. Before, the secret check only matched one at the start of a line, so that request went to the cloud. A `JWT_SECRET=...==` value with base64 padding and a quoted value holding an escaped quote are caught now too; both were missed before. Code such as `const TOKEN = process.env.TOKEN;` still does not count. None of the 2,308 prompts in `data/rule5_prompts.jsonl` and the outcome-bench fixture is flagged.
- The dashboard runs on Vite 6.4.6 instead of 5.4, which fixes critical dev-server advisories (path traversal, cross-origin script execution; GHSA-4w7w-66w2-5vf9, GHSA-9jrq-w75r-8gcw and others). Run `npm install` in `dashboard/` to get it.
- The dashboard's CSV export leaves `saved_usd` empty when a request has none, as it does `spent_usd`, instead of writing 0. Escape now closes the request detail.
- The dashboard's request filter listed `local` and `cloud` twice when the tiers have those names, as setup names them, and React warned about duplicate keys on every refresh. Its Settings page now says `ts` is Unix milliseconds, not ISO-8601, and names the per-tier `supports_tools` and `max_context_tokens` keys instead of the old ones.
- The dashboard's request detail shows `saved_usd` to six decimal places, like `spent_usd`, instead of the raw float, which printed a local request's saving as `$0.0000050999999999999995`. `report --json` and `GET /api/requests` still carry the unrounded numbers, as JSON numbers do.

## [1.2.0] - 2026-12-18

The background router, thinking turned off on local thinking models, private-content routing, and uninstall scripts. This release has everything in 1.2.0-rc.1 below, plus the changes here.

### Added
- `max_completion_tokens` on a `[[tier]]` sets that tier's output limit when the client sets none, and setup's Groq preset writes 16384. Before, Groq applied its own default of 3072 tokens, hidden reasoning included, so long cloud answers ended mid-sentence: "what is the OSI model in detail step by step" stopped at exactly 3072 tokens, while the full answer needed 3162. The limit is a ceiling, not a target, and Groq does not count it against a free key's tokens-per-minute. Like `reasoning_effort`, it is replaced or removed on failover. Run setup again, or add the line to your Groq tier, to get it.
- `slm-router ask` says `(cut off: ...)` when an answer stops at the model's output limit, instead of ending silently mid-sentence.
- `GET /api/requests?limit=N` returns the newest request-log rows, newest first, with `id` and `model` added. N defaults to 500 and is capped at 5000, and only the log's last 4 MiB is read, so a log that has grown for months stays cheap to serve. It sits behind the same bearer auth as the rest of the router. The separate `dashboard/` app reads it, and its dev proxy sends `ROUTER_API_KEY` as the bearer token when that is set. Before, the dashboard had no endpoint to read and only ever showed demo data.
- `routing.context_turns = N` makes rule 5 also score the N user messages before the last one, each on its own, so a follow-up such as "why?" in a hard conversation goes to the cloud even without a session pin (a client that sends a new `X-Session-Id` each turn, or a pin that expired). Off (0) by default, so routing does not change unless you set it.
- `routing.detect_personal_data = true` keeps an auto-routed request that holds an email address or a phone number on local tiers, like a secret. Off by default, because it sends more requests local-only, and those fail when the local model is down. Addresses at `example.com`, asset names such as `icon@2x.png`, timestamps, IP addresses, dates, UUIDs and lists of same-width numbers such as `1024 2048 4096` do not count. Names are not detected.
- `slm-router stats --watch [SECS]` redraws the summary in place every SECS seconds (default 2) until Ctrl+C, like `docker stats`, for a live view without a browser.
- The project is licensed under MIT or Apache-2.0, at your option. Before, it had no license file, so nobody was allowed to use or fork it.
- `scripts/outcome_bench` labels prompts by outcome instead of by hand: a prompt is local when the local model's own answer passes. Its fixture is 400 databricks-dolly-15k and 100 GSM8K prompts, and every stage resumes from a cache in `outcome_out/`.

### Changed
- `scripts/eval.py --bench` prints 95% Wilson intervals next to the false-local rate and accuracy, and the README table shows them. On 120 prompts the router's 26.7% false-local rate spans 17.1% to 39.0%.
- The uninstall one-liners in the README download the scripts from the latest release, like the installers, instead of from the main branch.

### Security
- `serde_json` is updated to 1.0.157. Before, one crafted request body of about 1.7 MB (`RawValue` strings nested inside each other) overflowed the stack while it was parsed and crashed the router (RUSTSEC-2026-0650); it is now a 400. RUSTSEC-2026-0649 and RUSTSEC-2026-0659 are fixed by the same update.

## [1.2.0-rc.1] - 2026-12-03

Release candidate for 1.2.0: the background router, thinking turned off on local thinking models, private-content routing, and uninstall scripts. Install it with the one-liner, pinned to this release, to try it before 1.2.0 is final. `latest` still points to 1.1.0.

### Added
- `reasoning_effort` on a `[[tier]]` is sent to that tier when the client sets no reasoning effort of its own, and setup writes `reasoning_effort = "none"` for a local model that thinks. Before, a thinking model like `qwen3.5:4b` reasoned at length before every answer: "what is the OSI model" took 17.2 s through `slm-router ask`, and now takes 6.8 s. On failover the key is replaced or removed, so local's `"none"` never reaches a cloud model that rejects it, as Groq's `gpt-oss-120b` does. An unknown value is a config error, because Ollama ignores it silently. Run setup again, or add the line, to turn it on for an existing config.
- `slm-router start`, `stop` and `status` run the router in the background, so no window has to stay open. `start` checks the config and keys in your window first, then returns once the router answers. Its output goes to `slm-router.out.log` next to the config.
- `slm-router start --at-login` also starts the router every time you log in, and `stop --at-login` undoes it. Setup offers this too, defaulting to no. It writes one small file: a `.cmd` in the Startup folder on Windows, a LaunchAgent on macOS, or an XDG autostart entry on Linux desktops.
- Uninstall scripts, `uninstall.ps1` and `uninstall.sh`, run the same way as the installers. They stop the router, remove the login file, the binary and (on Windows) its PATH entry, and ask before deleting the settings folder, which holds the API key. Before, removing it meant finding each of those by hand. They also remove 1.1.0.
- `slm-router ask` works with no router running: it starts one just for that question (it loads the model first), answers, and exits.
- `failover_on_429 = true` on a `[[tier]]` moves a request up the ladder when that tier is rate limited (429), instead of relaying the 429. It is off by default, so nothing changes unless you set it. An unpaced eval on Groq's free tier got 429 on 24 of 71 cloud requests; with a paid tier above it, those now get an answer.

- `supports_vision` on a `[[tier]]` says whether it takes images and files, apart from `supports_tools` (tools, `tool_choice`, JSON-schema output). Left out, it copies `supports_tools`, so existing configs route as before. The routing library's `Features` gains `needs_tools` and `needs_vision`.

- Teach the router from your own traffic. Set `prompts_path` under `[log]` and the router saves each request's last user message there; it never saves requests that hold a secret or a private cue. After a bad local answer, `slm-router label cloud` marks that prompt, and `slm-router label local` marks one the cloud answered that local could have. The labels go to `slm-router.labels.jsonl` beside the config, and `slm-router calibrate` now reads that file when you give no `--labels`. Before, the only way to calibrate was a labelled file written by hand, because the request log holds no prompt text. Setup leaves a commented `prompts_path` line in the config it writes.
- `routing.private_cues` lists words, such as a project codename or a client's name, that keep an auto-routed request on local tiers.

### Changed
- A model of `slm-router/<name>` that names no tier, such as the typo `slm-router/locl`, is now a 400 `model_not_found`. Before, it quietly routed as `slm-router/auto`, so a request meant to stay local could go to the cloud.
- An auto-routed request that holds a secret is now routed as `local-only`, so it never reaches the cloud. That covers any message or tool call with an API key that has a known prefix (`sk-`, `gsk_`, `ghp_`, `AKIA`, `AIza` and others), a PEM private key, or a line such as `DB_PASSWORD=...`. Like `local-only`, it gets a 503 rather than a cloud answer when the local model is down. The log shows `policy: local-only` for it. A forced model or a policy header is left alone. Set `routing.detect_secrets = false` to route such requests as before.
- Setup writes `supports_tools` and `supports_vision` from the model's own capabilities. Before, a local model with tools but no vision got `supports_tools = false`, so every tool request, which coding agents send on every turn, went to the cloud. Run setup again to get the new flags. Its Groq preset now says `supports_vision = false`, so a hard image request stays on a local vision model instead of getting Groq's 400.
- Setup's "Start the router now?" now starts it in the background and gives the prompt back, instead of holding the window.
- Re-running setup while the background router runs stops it and keeps its port, so apps keep their address.
- The installers stop a background router before replacing the binary, and start it again afterwards. Before, the update failed while the router was running.

## [1.1.0] - 2026-11-29

Easy install and setup: a one-line installer, a setup wizard that measures your local model, an optional cloud step, and `slm-router ask`. This release has everything in 1.1.0-rc.1 and rc.2 below, plus fixes from their live tests.

### Added
- `slm-router ask` prints the answer as it streams in, so a long local answer shows text right away instead of a blank screen. A thinking model shows `(thinking...)` while it reasons.

### Fixed
- When a key is set both as an environment variable and in the `.env` file next to the config, with different values, `serve` warns at startup. The warning says which value is used (the environment's) and how to remove a stale variable. In a live test, an old `GROQ_API_KEY` left over from 1.0.0 silently beat the key setup had just saved, and every cloud request got a 401. Setup's own note about this now gives the same command.

## [1.1.0-rc.2] - 2026-11-29

Second release candidate for 1.1.0, with fixes from the first live test of rc.1.

### Fixed
- Setup's last question, "Start the router now? [Y/n]", now starts the router on any answer except `n` or `no`. In the first test a user typed the serve command there, which counted as no, so nothing started. The command to start it later is shown only when you decline.
- `serve`, run in a terminal, now says that the router runs in that window, that `slm-router ask` goes in another one, and that Ctrl+C stops it.

## [1.1.0-rc.1] - 2026-11-29

Release candidate for 1.1.0: easy install and setup. Install it with the one-liner below, pinned to this release, to try it before 1.1.0 is final. `latest` still points to 1.0.0.

### Added
- One-line installers attached to each release:
  - `install.ps1` for Windows, in PowerShell 5.1 or 7.
  - `install.sh` for Linux x86_64 and macOS on Apple silicon.

  Each downloads the binary, checks its SHA-256 and installs it for the current user without admin rights. It then adds the binary to PATH and starts `slm-router setup`. `SLM_ROUTER_VERSION` pins a release.
- Each release binary now ships with a `.sha256` file.
- `slm-router setup`, an interactive wizard.
  - It lists your Ollama models or downloads one, and you choose the one that answers locally.
  - It measures that model on your machine: load time, how much fits in GPU memory, and tokens/s. A model that will feel slow gets a warning and the offer of another.
  - It writes a working config with timeouts set from those measurements and a free port.
  - The config goes in the user config folder: `%APPDATA%\slm-router\` on Windows, `~/.config/slm-router/` elsewhere.
  - An existing config is kept unless you say otherwise, so upgrading through the installers does not repeat the wizard.
- Every command now also finds its config in the user config folder, after `./slm-router.toml`.
- Running the binary with no arguments when no config exists starts `setup`. This covers a double-clicked exe.
- Setup can add a cloud model for hard questions: Groq, OpenAI, or any OpenAI-compatible provider. The key stays hidden as you paste it. Setup checks it with the provider and saves it in a `.env` file next to the config (owner-only on Unix). Skipping keeps the config local-only.
- `serve` reads API keys from the `.env` file next to the config when the variable is not set in the environment. A real environment variable always wins.
- Setup ends by offering to start the router. Press Enter and it serves the new config, warmed up, and asks it one test question.
- `slm-router ask "..."` sends one question to the running router. It prints the answer, then the tier that answered, the reason, whether the request failed over, and the time taken. It works in any terminal, PowerShell 5.1 included, so no pasted shell helpers are needed.
- Every reply the router relays now carries `x-slm-router-tier` and `x-slm-router-reason` headers. This covers full and streamed replies, so any client can see which tier answered and why.

### Changed
- `serve`'s "cannot bind" error now suggests `--bind` or re-running `setup`.

### Fixed
- `serve --warmup` now waits up to the read timeout for a cold model load, instead of giving up at the first-byte timeout. It warns when the load takes longer than `first_byte_timeout_ms`.
- `/v1/responses` now returns a 400 when `instructions` is not a string, `stream` is not a boolean, or `tools` is not an array. Before, the request was routed on a misreading of it: `stream: "yes"` counted as not streaming. A `null` is still accepted. Requests that follow OpenAI's documented types are unaffected.
- The router's own error bodies include `"param": null`, as OpenAI's do.
- A bad `routing.classifier_threshold` is rejected when any command loads the config, not only by `serve`.

## [1.0.0] - 2026-11-28

The first stable release. The surface listed under Stability in [SPEC.md](SPEC.md) (endpoints, config schema 1, log schema 1, `report --json` schema 1, the CLI and `decide()`) now only changes in a major version.

### Added
- `server.max_inflight_body_bytes` (default 256 MiB, at least `max_body_bytes`): a request-body budget shared by all open requests. Each request reserves its `Content-Length`, or `max_body_bytes` if it sends none, after auth and before its body is read. A request that does not fit waits instead of failing, so a burst of huge prompts can no longer exhaust memory.
- `scripts/eval.py --pace SECONDS` waits before each request, so a live eval stays under a free-tier provider's rate limit.

### Verified
- All five live tests pass against Groq `openai/gpt-oss-120b` and Ollama `llama3.2:1b`.
- The first measured bill: a 160-request eval on real Groq saved 41.4% against always-cloud (34.4% after charging misroutes back), with no easy prompt sent to cloud. The numbers are in the README.
- Ollama sends a non-streamed reply's headers only when generation ends, so on a local tier the first-byte timeout bounds the whole non-streamed answer. The rc.2 note that long answers are no longer cut off once their headers arrive therefore applies to remote tiers, not Ollama. Stream long local answers, or raise `first_byte_timeout_ms`.
- The OpenAI preset (`gpt-6.2-sol`) is documented from OpenAI's docs and has not been called by the live tests.

### Documentation
- How to rotate the log safely: it is reopened on every write, so moving it aside works.

## [0.9.0-rc.2] - 2026-11-28

Second release candidate for 1.0.0: fixes from a pre-1.0 audit. Four of them change behaviour you can see; check them before upgrading.

### Changed (check before upgrading)
- Under a configured `local-only` or `cloud-only` policy, an `X-Router-Policy` header naming the other policy is now a 400 `policy_conflict`. It used to be ignored silently. `auto` in the header, or the configured policy itself, is still accepted.
- `serve` now refuses to start when a tier's `api_key_env` variable is unset or empty. It used to start and send requests without a key.
- Fingerprint session ids (`fp-…`, used when no `X-Session-Id` is sent) are keyed per process. They stay stable within a run, so pinning works as before, but they change on every restart and can no longer be recomputed from a guessed prompt. Log analysis that joins `session_id` across restarts will see new ids.
- The first-byte timeout now covers only the response headers of a non-streamed request, so a long answer is no longer cut off once its headers have arrived.

### Added
- `read_timeout_ms` on `[[tier]]`, `[local]` and `[cloud]` (default 120000): the longest wait for any single read from that tier. A streaming client that reads nothing for that long is dropped, and its upstream request is cancelled.
- `serve` shuts down gracefully on Ctrl+C or SIGTERM (systemd, `docker stop`): it stops accepting connections, then lets open requests finish and log.
- Upstream `retry-after`, `x-ratelimit-*`, `x-request-id` and `content-type` headers are relayed with the reply. Other upstream headers are still dropped.
- CI runs `cargo audit` and builds the Docker image.

### Fixed
- Local tiers never go through `HTTP_PROXY` or system proxy settings, so their prompts cannot leave the machine through a proxy. Redirects are not followed for any tier.
- A router-originated 502 no longer includes the upstream URL.
- An error reply no longer pins the session to the tier that sent it.
- A stream that breaks mid-line closes the half-sent event before its `stream_interrupted` error frame, so clients can parse the error.
- `Authorization: bearer …` is accepted in any case, as RFC 7235 requires.
- Very large prompts go to cloud on length before keyword scoring, which used to take seconds and hundreds of MB.
- A huge `breaker_cooldown_ms` (capped at a day) and huge token counts in `stats` can no longer overflow.
- SPEC now names the `context_length_exceeded` error, and a test checks that every error code and routing reason in the code is documented.

## [0.9.0-rc.1] - 2026-11-28

Release candidate for 1.0.0. It replaces the 0.7.0, 0.8.0 and 1.0.0 version numbers used during development, none of which were tagged. 1.0.0 follows once packaging, presets and real cloud endpoints are verified.

### Added
- `slm-router report [--since] [--json]` prints the log summary as a Markdown report (overview, latency, reasons, tiers, errors), or with `--json` as JSON (schema version 1) for scripts. It uses the same aggregation as `stats`, so the numbers always match. A missing log gives a zero summary.
- `slm-router calibrate --labels FILE` scores your own prompts labelled `local` or `cloud` with the embedded classifier and suggests a `classifier_threshold`. It optimises a target rather than keeping every local prompt local, so it is far less sensitive to one noisy or mislabelled prompt than the strict rule. The default is the best F1 at catching cloud prompts; `--min-local-recall R` or `--max-false-local F` switch to a retention floor or a false-local ceiling. Before the suggestion it prints a table comparing the suggested, current and strict thresholds by local retention, false-local rate and accuracy. Prompts over `complex_prompt_tokens` are skipped, and the config is never rewritten.
- `slm-router init [--path FILE] [--force]` writes the documented example config, which is compiled into the binary. It refuses to overwrite an existing file without `--force`, and writes through a temp file in the same directory so a failed write never leaves half a config.
- `[[tier]]` presets in the example config at the providers' listed prices on 2026-11-28:
  - local Ollama (unpriced);
  - Groq `openai/gpt-oss-120b` ($0.15 / $0.60);
  - OpenAI `gpt-6.2-sol` ($2.00 / $10.00). It is a reasoning model, so omit `temperature` and `top_p`. Its preset sets `supports_tools = false`, because it takes tools only on `/v1/responses`, so Chat Completions tool calls go to the Groq tier.

  There is no Anthropic preset: its OpenAI-compatible endpoint rejects fields clients commonly send, such as `temperature` below 1 on current models.
- Optional top-level config `version`. Absent or `1` is accepted, and any other value is rejected at startup with a clear message. The example config sets `version = 1`.
- macOS (Apple silicon) binary `slm-router-macos-aarch64` on each release.
- `Dockerfile` (non-root Debian image, `serve --bind 0.0.0.0:8080`) and `contrib/slm-router.service`, an example systemd unit. No image is published.
- SPEC lists the surface planned to be stable from 1.0.0: the endpoints, config schema 1, log schema 1 (its 21 fields, reasons and outcomes, pinned by a test), `report --json` schema 1, the CLI and the `decide()` signature.
- A hidden `slm-router route --prompts FILE` (not in `--help`, not covered by the stability promise) prints the routing decision (tier, target, reason, classifier score) and its time in microseconds for each prompt, offline, with the same code a served request runs.
- `python scripts/eval.py --bench` (`scripts/routing_bench.py`): a held-out 120-prompt routing benchmark (`tests/fixtures/routing_bench.json`). It compares always-cloud, two length cutoffs and the release binary on local share, false-local rate, accuracy, cost reduction and routing latency, after a leakage check against the training and tuning prompts. Results are in the README.
- `tests/live_cloud.rs` runs five live checks against local Ollama and a real Groq or OpenAI tier: local routing, forced cloud, streaming with exact usage, tool calling and failover. It is ignored in the offline `cargo test`. On OpenAI (`gpt-6-luna`) the tool-calling case sends `reasoning_effort: "none"`, which that model needs for Chat Completions tools.

### Changed
- The example config no longer uses `gpt-4o`, which OpenAI retires from the API on 2027-01-14 along with `gpt-4o-mini`. The `[[tier]]` preset's top tier is `gpt-6.2-sol`, and the legacy `[cloud]` section now points at Groq `openai/gpt-oss-120b` ($0.15 / $0.60), because that form sends Chat Completions tool calls to the cloud and the live tests (`tests/live_cloud.rs`) cover Groq's tool calls. The OpenAI live tests use `gpt-6-luna`, not the preset's `gpt-6.2-sol`.
- `stats` and `report` skip log lines whose `v` is not 1 instead of misreading them. Lines without `v` are still read as version 1.

## [0.6.0] - 2026-11-28

### Added
- N tiers: a `[[tier]]` list of any number of OpenAI-compatible upstreams, cheapest first, each with `local`, `supports_tools`, `max_context_tokens`, `stateful`, `hard`, optional prices, a first-byte timeout and its own circuit breaker. Each request goes to the cheapest tier the policy allows that passes the stateful, capability, context and Rule 5 checks.
- `slm-router/<tier name>` forces a tier; `/v1/models` lists every tier name.
- `tier` field in every log line (the serving tier's name) and a `tiers:` line in `stats`.
- `tier_unavailable` routing reason, for a remote tier that was unreachable or answered 5xx and was failed over.
- Config checks: prices must be >= 0, and a tier sets both prices or neither.
- Startup warnings, never fatal: `[routing] local_supports_tools` / `local_max_context_tokens` set with `[[tier]]` (they are ignored; set `supports_tools` / `max_context_tokens` on each tier), and a cheaper tier priced above the top tier (its `saved_usd` would be negative).

### Changed
- Failover and pins move up the ladder only. A failed-over request logs the first hop's reason.
- `serve --warmup` warms every local tier in parallel.
- `slm-router/local` or `slm-router/cloud` with no matching tier returns 400 `model_not_found` instead of routing automatically.
- The legacy `[local]` + `[cloud]` config keeps working unchanged as a two-tier ladder named `local` and `cloud`; the log's `target` field still says `local` or `cloud`.

## [0.5.0] - 2026-11-26

### Added
- `classifier_score` in every log line: the Rule 5 classifier's probability for the last user message (3 decimals, `null` when the classifier is disabled or the prompt is long enough that rule 5 skips it), so `classifier_threshold` can be tuned on real traffic.
- `stats` reports routing reasons by count, errors by outcome (client disconnects on their own line), and how many requests have estimated token counts.
- `400 invalid_request_error` when a streamed chat request's `stream_options` is not an object.
- `server.request_stream_usage` (default `true`) to turn the usage request off for an upstream that rejects `stream_options`.

### Changed
- Streamed chat requests are sent with `stream_options.include_usage: true`, so token counts and `saved_usd` are exact instead of estimated. The extra usage chunk is hidden from clients that did not ask for it; clients that asked get the stream unchanged.
- README roadmap now runs to v1.0.0 (N tiers, `calibrate`, install tooling, stable schemas), and SPEC's out-of-scope list points to those milestones.

## [0.4.0] - 2026-11-26

### Added
- Embedded Rule 5 classifier: a 64 KB int8 logistic-regression model over hashed word and character n-grams, compiled into the binary. It scores a 2 KB prompt in under 50 µs with no I/O.
- `classifier_threshold` config (default 0.78, calibrated on the dev split only) and a new `classifier` routing reason in the log.
- Training pipeline: `scripts/corpus.py`, `scripts/judge.py` and `scripts/train.py`, plus a judged corpus of 1,808 synthetic prompts in `data/`.
- Parity fixtures that check Rust and Python featurize and score identically.
- Blind holdout v3 with a CI gate: the classifier must raise hard-prompt recall by at least 0.25 over keyword cues alone.

### Changed
- Rule 5 sends a prompt to cloud if it is long, if keyword cues reach `complexity_threshold`, or if the classifier reaches `classifier_threshold`. Hard prompts caught on holdout v3 rose from 4/20 to 16/20, with zero easy prompts sent to cloud.
- **The classifier is on by default**, so some prompts with no cue words now go to cloud. Set `classifier_threshold` above 1.0 to turn it off.

## [0.3.0] - 2026-11-25

### Added
- Local circuit breaker: after `breaker_failures` (2) consecutive unreachable or 5xx replies, local is skipped for `breaker_cooldown_ms` (30 s), then one probe is let through. Skipped auto requests fail over with reason `circuit_open` (counted as failovers in `stats`); forced-local and `local-only` requests get 503 while it is open. `breaker_failures = 0` disables it.
- `scripts/eval.py`: a repeatable live routing eval that joins the router's log by session id.
- Offline routing eval fixture with dev and holdout splits, plus llama3.2 token ground truth.

### Changed
- Token estimate uses symbol density instead of chars/4. It lands within 0.90–1.45x of llama3.2:1b's real counts, compared with 0.33–1.41x before.
- Rule 5 scores the last user message on reasoning, debugging and code signals instead of only checking long messages for reasoning cues. New keys: `complexity_threshold` (default 2) and `hint_cues`; the built-in `reasoning_cues` list grew (adds `show that`, `justify`, `trade off`).
- **Default `cue_min_chars` is now 0** (was 200), so keyword cues also count in short messages; set it back to 200 for the old behaviour.
- The context check keeps 512 tokens free for the reply.
- **Default `local_max_context_tokens` is now 4096** (was 8000), matching what Ollama actually loads for llama3.2:1b.
- **Failovers no longer pin the session to cloud**, so one local blip no longer moves a whole conversation off the local model.

## [0.2.0] - 2026-11-25

### Added
- `POST /v1/responses` passthrough, streaming and non-streaming, through the same routing pipeline as chat.
- Stateful Responses requests (`previous_response_id`, `conversation`, `store: true`, `background: true`, item references) always go to cloud.
- `501 responses_unsupported` when an upstream has no `/v1/responses`.

### Changed
- Routing, failover, pinning and relay are shared between endpoints in `app/dispatch.rs`.

## [0.1.1] - 2026-11-24

### Added
- Release workflow that attaches Linux and Windows binaries to each `v*` tag.
- `scripts/bench.py --ab`: a pinned vs unique-session benchmark.

### Changed
- Pin eviction is amortised O(1) with a deterministic order.

### Fixed
- `ROUTER_API_KEY` is compared in constant time.
- `stats` streams the log line by line instead of reading it whole. A line with invalid UTF-8 now counts as unreadable instead of failing the command.

## [0.1.0] - 2026-11-24

### Added
- Headless OpenAI-compatible proxy: `/v1/chat/completions` (streaming and non-streaming) and `/v1/models`.
- Pure `decide()` routing: forced model or policy, session pin, capability (images, tools, JSON schema), context size, complexity, then local by default.
- `auto`, `local-only` and `cloud-only` policies. Clients can tighten the policy with `X-Router-Policy` but never loosen it.
- Session pinning by `X-Session-Id` or prompt fingerprint, with an idle TTL and a bounded in-memory LRU table. Pins only escalate from local to cloud.
- Failover from local to cloud before the first byte reaches the client.
- Unknown request fields pass through to the upstream untouched.
- Bearer auth, OpenAI-style error bodies, and a configurable `max_body_bytes` (default 64 MiB).
- One metadata-only JSONL log line per request, and `slm-router stats [--since]`.
- `slm-router.example.toml`, CI (fmt, clippy, tests) and `scripts/bench.py`.

[Unreleased]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.8.1...HEAD
[1.8.1]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.8.0...v1.8.1
[1.8.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.2.0-rc.1...v1.2.0
[1.2.0-rc.1]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.1.0...v1.2.0-rc.1
[1.1.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.0.0...v1.1.0
[1.1.0-rc.2]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.1.0-rc.1...v1.1.0-rc.2
[1.1.0-rc.1]: https://github.com/yashwardhan-rao/SLM_Router/compare/v1.0.0...v1.1.0-rc.1
[1.0.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.9.0-rc.2...v1.0.0
[0.9.0-rc.2]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.9.0-rc.1...v0.9.0-rc.2
[0.9.0-rc.1]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.6.0...v0.9.0-rc.1
[0.6.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/yashwardhan-rao/SLM_Router/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/yashwardhan-rao/SLM_Router/releases/tag/v0.1.0
