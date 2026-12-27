# Plan: easy setup, model and provider pickers, faster local answers

Written 2026-11-29, at the end of a live test session. Hand this file to the next session as the brief.

**Superseded in part (2026-11-29):** the open questions were answered and the install and `setup` work
moved to [install-and-setup.md](install-and-setup.md), which replaces P2 here. P1, P3 and P4 remain
follow-ups.

**Status (2026-12-26): history.** All of it shipped in 1.1.0 and 1.2.0 except `demo` and a generic
`extra_body`. Open items are in [install-and-setup.md](install-and-setup.md).

## Why: what the user hit

The user installed v1.0.0 by following a hand-written guide. Their words: *"it isnt quick enough and the
setup was so bad, the ux was just awful"*. They asked for:

1. A much easier setup phase.
2. An easy way to **select the local model** during setup.
3. A way to select a **cloud provider that is cheaper than their main one** (see open question 1).

What made it painful, all observed on this machine (Windows 11, RX 9070 XT 16 GB, 31 GB RAM):

- Too many manual steps: download the exe, `init`, edit 3 TOML lines with a PowerShell regex, set an
  env var, open two windows, paste two PowerShell helper functions just to send a request.
- Shell trouble: the helpers needed PowerShell 7 (`-SkipHttpErrorCheck`), but the user's default
  terminal is Windows PowerShell 5.1. On Windows 5.1, `Set-Content` also writes ANSI. Docs must not
  depend on shell snippets.
- Port 8080 (the default) is taken by Steam on this machine, so the router could not bind until the
  port was changed by hand.
- With the defaults, the 27B **never answered**. `first_byte_timeout_ms = 15000`, but a cold load of
  `qwen3.8:27b` takes 19 s. The request timed out, failed over, Ollama abandoned the load, and the
  next request started over; after 2 failures the breaker opened. It worked at 120000.
- Slow answers. The 27B uses 18 GB loaded, so 20% of it runs on the CPU, at about 11–14 tokens/s.
  It is a thinking model: "count 1 to 5" took 23 s streamed, and "name three colours" used
  3,674 tokens on the 4B. A small `max_tokens` returned empty content.
- The default cloud (Groq `gpt-oss-120b`) rejects images and `store: true`. The router routes both
  there correctly and relays Groq's 400.
- `reasoning_effort: "none"` turns thinking off through Ollama's `/v1` (6 tokens in 0.11 s instead of
  702 tokens in 6.4 s). Groq rejects that value with a 400, so a client cannot send it when auto-routing.

## State of the repo when this was written

- Uncommitted on `main`, 37 files. They hold the review fixes (C1, C2, S1–S7, N1–N9) and the warm-up
  fix: `src/warmup.rs` waits up to the read timeout and warns when a cold load outlasts
  `first_byte_timeout_ms`. All verified: clippy, 36 test suites, and live against the 27B.
  **Ask the user before committing.** Branch first, using Conventional Commits.
- The trial folders `~/slm-router-trial` and `~/slm-test` hold test configs, logs and scripts
  (`battery.py`, `resil.py`, `death.py`, `client.py`), and are useful as a manual test bed.
  `qwen3.8:27b`, `qwen3.5:4b`, `llama3.2:1b/3b`, `phi4-mini` and `qwen2.5-coder:7b` are installed.
- On this machine live routers use ports 8090/8091.

## Target experience

```
slm-router setup      # one interactive command: pick models and providers, writes slm-router.toml
slm-router serve      # starts, warms up, prints a banner: tiers, port, a test command
slm-router ask "What is the capital of France?"     # in any shell: answer + where it went + why + time
slm-router demo       # runs the feature tour and prints one table
```

From download to the first answer should take about 2 minutes, with no hand-edited TOML, no shell
snippets and no env-var juggling.

## Phases (in order; each one ships on its own)

### P1. `ask` and `demo` commands (removes the helper-function UX)
- `slm-router ask TEXT [--model auto|local|cloud|<tier>] [--policy local-only|cloud-only]
  [--session ID] [--stream] [--url URL]`. It talks to the running router at the config's `bind`
  and prints the answer, then one line: `tier=local reason=default 2.2 s`.
- How `ask` learns the route: add response headers `x-slm-router-tier` and `x-slm-router-reason`.
  This is an additive HTTP change; record it in SPEC.md and the CHANGELOG. Reading the log instead is
  the fallback, but the headers are simpler and also help every other client.
- `slm-router demo` sends the tour and prints a table of feature, model, reason, time and first
  words. The tour: easy→local, hard→cloud, forced local/cloud, local-only, policy conflict 400, tools,
  session pinning, streaming, `/v1/responses`.
- Use reqwest (already a dependency). The output is plain text, so it works in PowerShell 5.1, cmd
  and bash.
- Tests: fake upstreams (`tests/common`), checking the headers and the demo table's rows.

### P2. `setup` wizard (the core ask)
Pure logic (choices in, config text out) goes in its own modules, with I/O at the edges. Keep every
file under 200 lines, for example `src/setup/{mod,prompt,ollama,providers,render}.rs`. Use plain
numbered stdin menus and no new crate. Add `--yes` / flags for non-interactive use and tests.

1. **Ollama check.** Is `http://127.0.0.1:11434` reachable? If not, say how to start it, then retry.
2. **Pick the local model.**
   - List the installed models (`GET /api/tags`) with their size and capabilities, which come from
     `POST /api/show` (`capabilities`: `tools`, `vision`, `thinking`).
   - Offer to pull a recommended one when none fits. Check the current tags on ollama.com at
     implementation time; don't hard-code guesses.
3. **Measure, don't guess.**
   - Load the choice and time the cold load. Then read `GET /api/ps`: `size_vram < size` means it
     spills to the CPU, so warn and suggest an installed model that fits fully.
   - Time a short answer to get tokens/s.
   - Set `first_byte_timeout_ms` from the measurement (at least 2× the cold load plus a typical
     answer; round up).
   - Set `supports_tools` from the capabilities. Images share that flag today; see P3.
   - WMI `AdapterRAM` caps at 4 GB (it reported 4293918720 for the 16 GB card), so never use it for VRAM.
4. **Pick cloud tiers.**
   - Show a dated catalogue of OpenAI-compatible providers with their per-million-token prices.
     Start from the example config's presets (Groq $0.15/$0.60, OpenAI $2/$10, both as of 2026-11-28),
     and re-check each price at implementation time.
   - Build the ladder: local → **cheap cloud** → the user's **main** provider. Order it by price, and
     mark the main one `hard = true` and `stateful = true` when it keeps `/v1/responses` state.
     Groq does not.
   - Validate each key with `GET /models` and a 1-token chat before writing anything.
5. **Secrets.** Ask for the key once and store it in a `.env` file next to the config (already
   gitignored). The router loads it at startup without overriding real env vars. That needs a
   small loader: no dependency, `KEY=VALUE` lines, a warning when the file is world-readable on Unix.
6. **Port.** Default to 8080, but probe it; if it's busy (Steam here), pick the next free port and say so.
7. **Write** the `[[tier]]` config with comments, run the same checks `serve` runs, and offer
   "start now?". Yes runs `serve --warmup` and then `demo` once, in one window.

Tests: fake Ollama `/api/tags`, `/api/show` and `/api/ps` and a fake provider `/models`. Script
stdin through an injected `BufRead`. Render a config from fixed choices and assert it parses and
validates.

### P3. Faster local answers
- **Per-tier request overrides.** `[[tier]] extra_body = { reasoning_effort = "none" }`, merged into
  the forwarded body for that tier only, after routing and failover choose it. That turns thinking
  off locally without Groq rejecting it. It is an additive config key: update the example, the SPEC
  config list and the `deny_unknown_fields` tests. `setup` offers a "fast mode" for thinking models.
- **Keep the model loaded.** Check whether Ollama's `/v1` honours `keep_alive` in the body; it is
  unverified. If it does, `extra_body` covers it. If not, document `OLLAMA_KEEP_ALIVE`.
- **Optional:** a separate `supports_images` flag. This was deferred on 2026-11-29 because it touches
  `Features`/`TierSpec`, 8 struct-literal sites, and the SPEC-frozen meaning of `needs_capabilities`.
  Only worth doing if the wizard finds a vision-capable local model (qwen3.8:27b is one) next to a
  text-only cloud.

### P4. Docs
- README Quickstart becomes: download → `setup` → `serve` → `ask` / `demo`. Every command must work
  in PowerShell 5.1.
- Move the manual TOML route to a "Manual configuration" section.
- `tests/docs.rs` must keep passing; add the new commands to the CLI list in SPEC.md.

## Open questions (ask the user at the start of the session)

1. **What is "my main thing"?** Which provider and model is the expensive main one (OpenAI
   `gpt-6.2-sol`? something else?), and which cheaper providers should the catalogue offer? Anthropic
   has no preset: its OpenAI-compatible endpoint rejects common fields (see the example config).
2. Should the local model be **fast** (fits fully in VRAM, thinking off) or **smart** (27B, slower)?
   The wizard can offer both, but which should be the default?
3. Commit today's uncommitted work first, on a branch? (Recommended.)
4. Start with P1 (quick win: `ask` / `demo`) or go straight to P2 (`setup`)?

## Constraints from CLAUDE.md and SPEC.md

- `cargo clippy --all-targets -- -D warnings && cargo test` must pass offline: fake every upstream.
- Files stay under 200 lines. Routing decisions stay pure.
- Within 1.x, config schema v1, the log schema, the HTTP surface and the CLI may only gain optional
  additions; nothing may be removed or change meaning. The 15 s `first_byte_timeout_ms` default stays
  (SPEC line 79); `setup` writes a measured value instead.
- Conventional Commits whose bodies say why. Never commit `.env` or keys.
- Bash-tool gotcha: one level of backslashes is lost, so write backslash text with Edit/Write.
