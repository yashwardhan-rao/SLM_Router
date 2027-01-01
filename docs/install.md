# Install and run

[← README](../README.md)

## Install

Run one command. It downloads the binary for your machine, checks its SHA-256, installs it for your user only (no admin rights), and starts `slm-router setup`. On Windows it also adds the binary to your PATH. On macOS and Linux it prints the line to add if `~/.local/bin` is not on your PATH yet.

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

### By hand

Download `slm-router-windows-x86_64.exe`, `slm-router-linux-x86_64` or `slm-router-macos-aarch64` from the [latest release](https://github.com/yashwardhan-rao/SLM_Router/releases/latest), with its `.sha256`, and rename it to `slm-router` (`slm-router.exe` on Windows). Put it in a folder on your PATH.

- **Linux and macOS:** run `chmod +x slm-router`.
- **macOS:** the binary is not notarised, so macOS may block a copy downloaded in a browser. Clear that with `xattr -d com.apple.quarantine slm-router`.
- **Windows:** the binary is unsigned, so SmartScreen may block a copy downloaded in a browser. Choose "More info", then "Run anyway".
- **Older Linux:** the Linux build links the system glibc of GitHub's current Ubuntu runner, so an older distribution needs a build from source.

### From source

```sh
git clone https://github.com/yashwardhan-rao/SLM_Router.git
cd SLM_Router
cargo build --release          # binary at target/release/slm-router
```

## Set up

The installer starts the wizard for you. To run it again later (or after a manual install), use:

```sh
slm-router setup
```

What it does:
1. Finds Ollama (at `OLLAMA_HOST` if you set it, else `127.0.0.1:11434`) and says how to install or start it if it is not running.
2. Lists your installed models, or helps you download one, and you choose the one that answers locally.
3. Measures that model on your machine: how long it takes to load, how much of it fits in GPU memory, and how fast it answers. If the model will feel slow, it says so and offers to pick another.
4. Optionally adds a cloud model for hard questions: Groq, OpenAI, or any OpenAI-compatible provider. You paste the key once, and setup checks it with the provider. Press Enter to skip this and keep everything on your machine. When you run setup again, Enter keeps the cloud model you have, and your old config is saved as `slm-router.toml.bak`. With a cloud model, it also asks whether to save your prompts (default no), so you can mark the local answers that fall short with `slm-router label cloud`.
5. Sets the timeouts from those measurements, and picks a free port: 8080, or the next free one if another program has 8080. To choose it yourself, run `slm-router setup --bind 127.0.0.1:8090` (since 1.6.0).
6. Writes the config to your user config folder, where every command finds it from any directory: `%APPDATA%\slm-router\slm-router.toml` on Windows, `~/.config/slm-router/slm-router.toml` elsewhere. A cloud key goes in a `.env` file next to it, so there is no environment variable to set.
7. Offers to start the router now. Press Enter and it starts in the background, warms up the model and asks it one test question, so you see it work. Your prompt comes back, and the router keeps running until `slm-router stop`.
8. Offers to start it automatically every time you log in (default no).

On an upgrade, when a config already exists, setup keeps it unless you say otherwise.

- **About the key:** it stays hidden as you paste it. Setup shows only how many characters arrived.
- **On Linux and macOS:** the `.env` file is readable by you only.
- **If the variable is also set in your environment:** that value wins over the file, and setup warns you when the two differ.

### Without the wizard

`slm-router init` writes the documented example config to `./slm-router.toml`. Edit its `[local]` and `[cloud]` models, or use the `[[tier]]` presets in it. Then set the cloud key in the variable its `api_key_env` names (e.g. `GROQ_API_KEY`), or put a `GROQ_API_KEY=...` line in a `.env` file next to the config. Secrets never go in the config itself.

## Run

Skip this if setup already started it. To run it in the background, with no window to keep open:

```sh
slm-router start      # then: slm-router status, slm-router stop
```

It runs until you stop it, even after you close the window. Its startup messages go to `slm-router.out.log`, next to the config, and `start` repeats any warning from them, such as a local model that is not pulled or not answering. Its request log, `slm-router.jsonl`, is there too unless `log.path` says otherwise. After you edit the config, run `slm-router restart`: the router reads its config only when it starts.

To have it start every time you log in, use `slm-router start --at-login`; `slm-router stop --at-login` undoes that. It writes one small file that runs `slm-router start` at login:
- Windows: `slm-router.cmd` in your Startup folder. At login it shows a minimised window for a moment.
- macOS: a LaunchAgent in `~/Library/LaunchAgents`.
- Linux desktops: `~/.config/autostart/slm-router.desktop`. On a server without a desktop, use `contrib/slm-router.service` instead.

A login start does not see variables set in your shell profile, so keep the cloud key in the `.env` file next to the config.

To run it in a window of its own instead, use `slm-router serve --warmup`; Ctrl+C stops it.

It binds the address in the config, `127.0.0.1:8080` unless setup picked another port. Binding to any non-loopback address requires `ROUTER_API_KEY`.

## Uninstall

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

## Docker and systemd

The [`Dockerfile`](../Dockerfile) builds a small Debian image that runs `serve --bind 0.0.0.0:8080`. A non-loopback bind is refused without `ROUTER_API_KEY`, so pass it. Inside a container `127.0.0.1` is the container, so point `[local] base_url` at `http://host.docker.internal:11434/v1` and keep the log on a volume. On a Linux host, Ollama listens only on `127.0.0.1` by default, which a container cannot reach: start it with `OLLAMA_HOST=0.0.0.0`, and keep port 11434 closed to your network with a firewall. `GET /health` needs the bearer key like every route, so a health probe sends `Authorization: Bearer $ROUTER_API_KEY`:

```sh
docker build -t slm-router .
docker run --rm -p 127.0.0.1:8080:8080 -e ROUTER_API_KEY=change-me -e GROQ_API_KEY \
  --add-host=host.docker.internal:host-gateway \
  -v "$PWD/slm-router.toml:/etc/slm-router/slm-router.toml:ro" \
  -v slm-router-log:/var/lib/slm-router \
  slm-router
```

No image is published to a registry. For a Linux host, [`contrib/slm-router.service`](../contrib/slm-router.service) is an example systemd unit (dynamic user, secrets from `/etc/slm-router/env`); install steps are in its header.
