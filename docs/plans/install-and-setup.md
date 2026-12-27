# Plan: make SLM Router easy to install and set up

## In simple terms

### The problem
Getting SLM Router working today takes about ten fiddly steps:
- Find the right file on GitHub, get past Windows' "unknown app" warning, and rename it.
- Edit a config file by hand and set a secret key in the terminal.
- Find out that port 8080 is already taken by Steam.
- Find out the timeout is too short for big models (the 27B never answered).
- Paste two PowerShell functions just to ask one question.

### The goal: three steps for anyone, on any computer
1. Paste **one install command**.
2. Answer a few questions in a **setup wizard**. The main one is picking your local model, the "basic guy".
3. It works. Ask it something with `slm-router ask "..."` from any terminal.

### Step 1: one-line install
You paste one line:
- **Windows:** `irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.ps1 | iex`
- **Mac or Linux:** `curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.sh | sh`

It then:
- Picks the right file for your computer.
- Checks the download is intact and untampered, by comparing its fingerprint (a "checksum") with the one published next to it.
- Puts it where your terminal can find it, so you type `slm-router` from any folder, with no renaming.
- Checks Ollama is installed. If it isn't, it tells you the one command to install it.
- Starts the setup wizard.

### Step 2: the setup wizard
1. It checks that Ollama is running. If it isn't, it tells you how to start it and waits.
2. It lists the models you already have: their size, and whether each can use tools or images or "thinks" before answering. You can also download another model from the wizard.
3. **You pick one.** The wizard then tests it on your machine:
   - how long it takes to load
   - how much of it fits on your graphics card
   - how fast it answers

   If it's too big or too slow, the wizard says so in plain words and lets you pick a smaller one. This is how it works for everyone: it measures each computer instead of guessing.
4. It fills in the settings from those measurements. The timeout comes out long enough that a big model like your 27B doesn't time out again.
5. **Cloud model (optional, skipped by default).** If you want hard questions to go to a cloud model, you choose a provider and paste the key once. The wizard checks the key works and saves it in a private file next to the config, so there are no environment variables to set.
6. It finds a free port, skipping 8080 if Steam has it.
7. It saves the config in your user folder, so `slm-router serve` works from any folder.
8. It finishes by starting the router and asking it one test question, so you see it work.

You can also start the wizard by double-clicking the downloaded exe, or by running `slm-router` with no config.

### Step 3: `slm-router ask`, which replaces your `Ask` and `Why` functions
```
slm-router ask "What is the capital of France?"
Paris.
tier=local reason=default failed_over=false 0.8 s
```
- It works in any terminal, PowerShell 5.1 included, with no pasted functions.
- The router also adds two labels to every reply: which model answered and why. `ask` reads them, and so can your own apps.

### What I won't touch
- **The 37 uncommitted files.** Those are yours to review first; a summary is at the bottom.
- **Not in this round:**
  - faster answers from "thinking" models
  - a `demo` command
  - builds for Intel Macs and ARM Linux
  - app-store installs (winget, Homebrew)

### How I'll check it works
- Each step is finished and tested before the next one starts.
- The automated tests use fake versions of Ollama and the cloud, so they need no internet.
- Then I try it for real on this PC:
  1. Make a test release (`v1.1.0-rc.1`, not a real release) and install it with the one-line command in the old Windows PowerShell.
  2. Pick your 27B and check the wizard warns that it spills to the CPU.
  3. Pick the 4B instead.
  4. Check the wizard skips port 8080.
  5. Run the router from a different folder and ask it a question.

Before writing any code I'll ask you about the branch. New work goes on its own branch, and those uncommitted files decide where that branch starts.

---

## Technical details (for the session that builds it)

### Part 1: installers
- **`.github/workflows/release.yml`:**
  - Write and upload `<asset>.sha256` (`sha256sum`, or `shasum -a 256` on macOS).
  - The ubuntu leg also uploads `install.sh` and `install.ps1`.
- **`install.ps1` (repo root, Windows PowerShell 5.1 safe):**
  - Download: force TLS 1.2, set `$ProgressPreference='SilentlyContinue'`, and map `PROCESSOR_ARCHITECTURE` to the asset. Take the version from `$env:SLM_ROUTER_VERSION`, else latest (`latest` skips `-rc` prereleases).
  - Verify and install: check the download with `Get-FileHash`, then install to `%LOCALAPPDATA%\Programs\slm-router\slm-router.exe`.
  - PATH: add the folder to the user `Path` and to `$env:Path`.
  - Errors: a locked exe means "stop slm-router first". Never `exit` inside `iex`; use `return` or `throw`.
  - Then: check for Ollama (`Get-Command ollama` or `/api/version`). Print `winget install Ollama.Ollama` if it's missing. Run `slm-router setup`.
- **`install.sh` (POSIX sh):**
  - Map `uname` to the asset: Linux x86_64 and macOS arm64. Anything else gets a "build with cargo" message.
  - Use curl or wget, and `sha256sum` or `shasum`.
  - Install to `${SLM_ROUTER_INSTALL_DIR:-$HOME/.local/bin}`, and print the PATH line if needed.
  - Run the Ollama check, then `slm-router setup </dev/tty` when a terminal exists.
- **`.gitattributes`:** add `*.sh text eol=lf`.
- **README Quickstart:** the one-liners first. Manual download is the fallback: SmartScreen "More info → Run anyway", rename, `chmod +x`, and the glibc limit.
- **Verify, don't assume:** that a script-downloaded exe skips SmartScreen. Also check whether `cargo-dist` gives the same with less work: it replaces `release.yml`, so use it only if it's maintained and verifies checksums.

### Part 2: config lookup and `setup`
- **Lookup** (new `src/config/locate.rs`):
  - Order: `--config` → `ROUTER_CONFIG` → `./slm-router.toml` if it exists → the user config file if it exists.
  - If none is found, fail with "no config found here or in <dir>; run slm-router setup".
  - The user dir is `%APPDATA%\slm-router\`, or `$XDG_CONFIG_HOME` / `~/.config/slm-router/`. Use std env vars only.
  - `src/cli.rs`: `config` becomes `Option<String>`. Update the 5 call sites in `src/main.rs`, `tests/cli.rs`, and SPEC user story 40.
- **CLI:**
  - Add `Setup { path, force }`.
  - Bare `slm-router` with no config found runs setup. With no arguments at all, end with "Press Enter to close".
  - Add both to SPEC's CLI list.
- **Wizard modules** (each file under 200 lines, no new crate, Ollama URL from `OLLAMA_HOST` or `127.0.0.1:11434`):
  - `src/setup/mod.rs`: the flow, generic over `BufRead + Write`.
  - `src/setup/ollama.rs`, which covers:
    - `/api/version`, `/api/tags`, and `/api/show` (`capabilities`)
    - `/api/pull`, streamed
    - measuring the chosen model:
      - unload with `keep_alive: 0`
      - load through `/api/generate` and read `load_duration`
      - `/api/ps` `size_vram/size` for the GPU share
      - a ~100-token `/api/chat` with `think: false`, giving tokens/s from `eval_count/eval_duration`
  - `src/setup/render.rs`: pure; choices in, TOML out.
- **Rules:**
  - `first_byte_timeout_ms = max(15000, round_up_5s(2 × load + 1000 tokens / tok_s))`, and `read_timeout_ms` is at least that.
  - `supports_tools = tools && vision`, because images share the flag.
  - Warn below 100% on the GPU or under ~15 tok/s.
  - `shortcut: no hardware probe, so starter suggestions aren't sized to the machine; add one if users keep picking models that spill.`
- **Starter list:** three sizes, used only when nothing is installed. Re-check the tags on ollama.com.
- **Port:** probe 8080 with `TcpListener::bind`, then 8081–8099.
- **Skipping cloud:** writes a one-tier local-only ladder. That is valid today (`config/check.rs`, `ladder::pick` falls back to the only tier). Stateful requests then get 400 `stateful_requires_cloud`; say so.
- **Write:**
  - Use an absolute `log.path` as a TOML literal string.
  - Validate with `Config::from_toml` + `validate()`.
  - Generalise `init::write` (`src/init.rs`) to take the text, and write atomically through it.
  - Don't overwrite without `--force` or a yes at the prompt.

### Part 3: optional cloud step
- Offer: Skip, the example config's presets (Groq, OpenAI, dated prices), or a custom URL and model.
- Validate the key with `GET {base}/models`.
- Write `.env` next to the config: `KEY=VALUE` lines, mode 0600 on Unix.
- New `src/dotenv.rs` (no crate) loads it in `serve`, never overriding real env vars.

### Part 4: `ask` and the route headers
- **Headers:** add `x-slm-router-tier` and `x-slm-router-reason` to every proxied reply, full and streamed.
  - Full replies: set them in `relay()` and the stream path in `src/app/dispatch.rs`, plus `stream::relay`. The values come from the `Guard` record (`tier`, `reason`).
  - Router-made errors are out of scope.
  - This is an additive change: note it in SPEC and CHANGELOG.
- **`slm-router ask TEXT [--model auto|local|cloud|<tier>] [--session ID] [--url URL]`:**
  - It finds the router from the resolved config's `bind`, with `ROUTER_API_KEY` if that's set, through reqwest.
  - It prints the answer, or the tool call, then `tier=… reason=… failed_over=… <secs> s`.
  - `failed_over` means `reason` is one of local_unavailable / tier_unavailable / circuit_open.
  - Non-200 replies print `HTTP <code>: <message>`, with a non-zero exit.
- **Setup's last step:** offer "start now?". Yes starts `serve --warmup` in-process, sends one `ask`, and keeps serving.

### Verification
- `cargo clippy --all-targets -- -D warnings && cargo test`, offline:
  - Fakes: fake Ollama `/api/*` and provider `/models` through `tests/common/fake.rs::spawn(Router)`.
  - Wizard: drive it with scripted stdin, and check the written config parses and validates.
  - Unit tests: `render`, the timeout rule, the port probe and `locate`'s order.
  - Headers: assert them on full and streamed replies.
  - `ask`: test it against a fake-upstream router.
- `tests/docs.rs` keeps passing.
- `shellcheck install.sh` if it's available.
- **Live:**
  1. Tag `v1.1.0-rc.1`. In `powershell.exe -NoProfile`, set `$env:SLM_ROUTER_VERSION`, then run the `irm | iex` line.
  2. Pick the 27B and expect the spill warning and a timeout of at least 120 s. Pick the 4B instead.
  3. Expect port 8080 to be skipped.
  4. Run `serve` from another folder, then run `ask`.
  5. Run `install.sh` in Git Bash or WSL.
- Write backslash-bearing files with Write/Edit, not Bash heredocs.

### Before coding
- Copy this plan over `docs/plans/install-and-setup.md`.
- Ask about the branch: the uncommitted files have to be sorted first.

---

## Follow-ups after 1.1.0 (to do)

Found in the live tests of 1.1.0-rc.1 and rc.2 on 2026-11-29, or deferred from this plan. Most important first.

- [x] **Uninstall scripts** (the user marked this as important). Done for 1.2.0. On Windows the script kills the router itself (only processes running the installed exe) instead of calling `stop`, which is a hard kill there anyway: that works with 1.1.0, which has no `stop`, and frees the exe from a router running in a window. Both scripts delete the login file directly, so it goes even when the binary is already gone. Ship `uninstall.ps1` and `uninstall.sh` next to the installers, used the same way (`irm .../uninstall.ps1 | iex`). They:
  - stop a background router first (`slm-router stop --at-login`), which also removes the login file
  - remove the binary folder (`%LOCALAPPDATA%\Programs\slm-router`, or `~/.local/bin/slm-router`)
  - remove the PATH entry the installer added
  - ask before deleting the settings folder (`%APPDATA%\slm-router` or `~/.config/slm-router`), which holds the config, the `.env` keys, the log, `slm-router.pid` and `slm-router.out.log`

  A `slm-router uninstall` command does not work well, because a running exe cannot delete itself on Windows. Test only against the throwaway key `HKCU:\Software\SlmRouterInstallTest`, never the real PATH.
- [x] **Run the router in the background, the way Ollama does.** Done on `feat/background` (for 1.2.0):
  - `start`, `stop` and `status`
  - `start --at-login`
  - `ask` with no router running
  - setup starting the router in the background
- [ ] **Check login start on real Linux and macOS desktops.** The autostart entry and LaunchAgent are written and unit-tested, but have never run at a real login.
- [ ] **Offer "Start the router now?" after "Keep it?"** Every upgrade through the installers keeps the config. The installer then restarts a router `start` had launched, but a first-time `start` is only suggested.
- [x] **Make "money saved" a real figure.** Done on `feat/real-spend` (for 1.3.0): measured cloud spend beside the estimate, and `prices_as_of` with a 180-day warning. Still open: cached-token and long-context rates, and a way to say a key is on a free plan. `saved_usd` is an estimate: local token counts times the top tier's listed price. It misses the hidden reasoning tokens a reasoning model bills, cached and long-context rates, and price changes. On a free tier the money really saved is $0.
  - Show measured cloud spend, from the cloud's own usage numbers, next to the estimate.
  - Say which price and date the estimate used, and warn when the prices are old.
  - Compute it in `report` from logged tokens and config prices, so the log schema does not change.
- [x] **Thinking models can come back empty.** Fixed in 1.2.0-rc.1 by the per-tier `reasoning_effort = "none"`, which setup writes for a local thinking model. Through the router, qwen3.5:4b can spend the whole 4096-token context thinking. The fix is a per-tier `extra_body` (e.g. `reasoning_effort = "none"`).
- [ ] **Measuring right after use can report a 0 s load.** The `keep_alive: 0` unload may not have finished before the timed load starts, which understates the timeout setup writes. Wait in `/api/ps` until the model is gone.
- [ ] **Not covered by any live test:** the OpenAI preset (`gpt-6.2-sol` matches OpenAI's pricing page, but has never been called), and `install.sh` on real Linux and macOS (Git Bash reports MINGW, so it needs WSL or a Mac).

## Routing and product gaps (found 2026-12-02)

From a review of what the router lacks. Each done item is on `feat/routing-gaps` (from `feat/background`), for 1.2.0.

### Done
- [x] **Separate tool and image flags.** `supports_vision` per tier; setup writes both. A local model with tools but no vision now keeps tool calls (every coding-agent turn) local.
- [x] **Fail over on 429.** `failover_on_429 = true` per tier, off by default.
- [x] **Keep private content local.** `routing.detect_secrets` (on by default) and `routing.private_cues` narrow `auto` to `local-only`.
- [x] **Learn from real traffic.** Opt-in `log.prompts_path`, `slm-router label local|cloud`, and `calibrate` reading the labels file by default.

### Follow-ups to those
- [x] **Ask about saving prompts in setup**, instead of a commented `prompts_path` line nobody reads. Asked only with a cloud tier, default no. For 1.5.0.
- [x] **Hint after a local answer in `ask`** when prompts are saved: "Not good enough? Mark it:  slm-router label cloud --id <id>". Only with a cloud tier, and not with `--url`, whose router's config `ask` cannot read. For 1.5.0.
- [x] **An `x-slm-router-request-id` reply header**, so an app can label the answer it got rather than "the newest". In 1.4.0.
- [ ] **Tell privacy narrowing apart from a `local-only` header in the log.** Both log `policy: local-only` today. A new reason value means log schema v2.
- [x] **Detect personal data (emails, phone numbers), not only secrets.** `routing.detect_personal_data`, opt-in, in 1.2.0.

### Small
- [x] **`slm-router restart`.** Changing the config meant `stop` and then `start`, since there is no hot reload. It loads the config before stopping anything. For 1.5.0.
- [ ] **Logs that stop growing.** A router started at every login never trims `slm-router.jsonl` or `slm-router.out.log`, and `stats` reads the whole file. SPEC rules out built-in rotation, so this needs a decision first.
- [x] **`GET /health`** with each tier's breaker state, for Docker, systemd and monitoring scripts. In 1.4.0; the dashboard shows it since 1.5.0.
- [x] **Client recipes in the README:** Open WebUI, Continue, Aider and Cline (base URL plus `slm-router/auto`). Docs only. In 1.4.0.
- [ ] **`/v1/embeddings`**, passed straight to the local tier, for apps that use one base URL for chat and embeddings. SPEC lists it as out of scope, so update SPEC too. Check first which apps really do this.

### Bigger bets (SPEC's post-1.0 list, opt-in)
- [ ] **Automatic escalation.** When the local answer looks weak, ask the next tier up, before the client sees it (non-streamed at first). 1.7.0 added `answer_check = "log"`, which only logs the local model's own check.
- [ ] **A classifier that reads the whole conversation.** It scores only the last user message, so a follow-up such as "why?" in a hard thread looks easy. 1.2.0 added the opt-in `routing.context_turns`, which scores earlier turns one at a time; a model trained on conversations is still to do.
- [ ] **A daily cloud spend cap.** After $X in a day, route as `local-only`. It needs measured spend first (see "Make money saved a real figure" above).

### Anything else we may want
- [x] **`ask` reads stdin**, so `cat notes.md | slm-router ask "summarise this"` works. In 1.4.0.
- [ ] **`slm-router chat`**, a multi-turn prompt in the terminal on one session.
- [ ] **Sign the Windows binary.** SmartScreen blocks a browser download today, which hurts "easy install".
- [ ] **More release builds:** Linux arm64 and macOS x86_64.
- [ ] **winget and Homebrew packages.** SPEC rules them out, so this needs a decision.
- [ ] **Anthropic `/v1/messages`**, so Claude Code could use the router. It is provider translation, which SPEC rules out and LiteLLM already does, so this needs a decision.
- [x] **Dashboard backend:** `GET /api/requests` serves the newest log rows; the dashboard computes its charts from them, so no `/api/stats` is needed.
