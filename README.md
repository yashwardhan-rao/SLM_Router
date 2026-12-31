<div align="center">

# SLM_Router

**Easy prompts to your local model, hard ones to the cloud. One small binary, one URL.**

[![CI](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/ci.yml/badge.svg)](https://github.com/yashwardhan-rao/SLM_Router/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/yashwardhan-rao/SLM_Router)](https://github.com/yashwardhan-rao/SLM_Router/releases/latest)
[![License: MIT or Apache-2.0](https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-blue)](#license)
[![Rust 2024 edition](https://img.shields.io/badge/rust-2024%20edition-orange?logo=rust)](Cargo.toml)

[Quickstart](#quickstart) · [How it works](#how-it-works) · [Benchmarks](#benchmarks) · [Documentation](#documentation) · [Changelog](CHANGELOG.md)

</div>

SLM_Router is an OpenAI-compatible proxy. It sends each chat request to a local [Ollama](https://ollama.com) model or a cloud model, keeps each conversation on one tier, and logs every decision with its latency, tokens and an estimate of the cloud cost it avoided. Your apps change only their base URL.

```console
$ slm-router ask "What is the capital of France?"
Paris.
tier=local reason=default failed_over=false 0.8 s
```

## Features

- **Drop-in.** Point any OpenAI SDK at it, or follow the [recipes](docs/apps.md#point-your-apps-at-it) for Open WebUI, Continue, Aider and Cline. Serves `/v1/chat/completions` and `/v1/responses`, streaming included.
- **Routes by difficulty.** Rules and a 64 KB classifier built into the binary decide in about 30 µs for a short prompt, with no extra model call.
- **Keeps secrets at home.** When the router spots an API key, a private key or a word you list, an auto-routed request stays on your machine, even if the local model is down. [What it does and does not catch](docs/routing.md#notes-on-the-diagram).
- **Survives a dead model.** Failover before the first byte, and a circuit breaker per tier.
- **Shows its work.** `stats`, a live terminal view (`stats --watch`), `report` and an optional [web dashboard](dashboard/README.md) show what ran where, what the cloud cost and what you saved. The request log never holds prompts or replies.
- **One file to run.** A single 10 to 14 MB binary for Windows, macOS (Apple silicon) and Linux (x86_64). No Python, no database.

## Quickstart

You need [Ollama](https://ollama.com) for the local model. Setup helps you install it and download a model. A cloud key is optional.

**1. Install.** This checks the download's SHA-256, installs for your user only (no admin rights) and starts the setup wizard.

Windows (PowerShell):

```powershell
irm https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.ps1 | iex
```

macOS or Linux:

```sh
curl -fsSL https://github.com/yashwardhan-rao/SLM_Router/releases/latest/download/install.sh | sh
```

**2. Ask something.**

```sh
slm-router ask "What is the capital of France?"
```

**3. Point your app at it.** Use the address setup printed; the default is port 8080.

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key="unused-on-loopback")
reply = client.chat.completions.create(
    model="slm-router/auto",  # or slm-router/local, slm-router/cloud
    messages=[{"role": "user", "content": "What is the capital of France?"}],
)
print(reply.choices[0].message.content)
```

**4. See what it did.**

```sh
slm-router stats --since 24h
```

> [!NOTE]
> Any model name that does not start with `slm-router/` means `auto`. An app hard-coded to a cloud model may therefore get its answer from your local one.

Manual install, building from source, Docker, start at login and uninstall are in the [install guide](docs/install.md).

## How it works

```mermaid
flowchart LR
    A["Your app"] --> R{"SLM_Router"}
    R -- "easy, or private" --> L["Local model<br/>(Ollama)"]
    R -- "hard, long, tools or images" --> C["Cloud model"]
    L -. "down or too slow" .-> C
```

The first rule that matches wins:

1. **You chose.** A forced model (`slm-router/local`) or a policy (`local-only`, `cloud-only`).
2. **The conversation has a home.** A session stays on its tier and only moves up, unless a message turns out to be private.
3. **The local model can't do it.** Tools, images or JSON-schema output go to a tier that supports them.
4. **It won't fit.** Prompts longer than the local context go up.
5. **It looks hard.** Length, keyword cues or the classifier say so.
6. **Otherwise, local.**

Private requests never fail over to the cloud. You can also list [more than two tiers](docs/routing.md#more-than-two-tiers), cheapest first. Every rule is explained in the [routing guide](docs/routing.md).

## Benchmarks

On 120 held-out, hand-labelled prompts, half easy and half hard:

| Router | Routed local | Hard prompts kept local | Accuracy | Saving\* |
| :--- | ---: | ---: | ---: | ---: |
| Always cloud | 0% | 0% | 50.0% | 0% |
| Length cutoff, tuned on other prompts | 29.2% | 0% | 79.2% | 28.8% |
| **SLM_Router** | **63.3%** | **26.7%** | **86.7%** | **49.6%** |

\* Against always using the cloud, after charging each wrongly local prompt again at cloud price.

> [!IMPORTANT]
> About one hard prompt in four still got the small model's answer. The sample is small and one person labelled it. When an answer matters, use `slm-router/cloud`.

A separate live run of 160 requests against Groq kept 55.6% local and cost 34% less than an always-cloud estimate, after the same correction. Methods, confidence intervals and every other run are in [benchmarks](docs/benchmarks.md).

## Documentation

| Guide | What is in it |
| :--- | :--- |
| [Install](docs/install.md) | Setup wizard, manual install, running in the background, Docker, systemd, uninstall |
| [Apps and API](docs/apps.md) | `ask`, SDKs, Open WebUI, Continue, Aider, Cline, headers, endpoints, `/v1/responses` |
| [Routing](docs/routing.md) | Every rule, private content, failover, more than two tiers, spend and savings |
| [Configuration](docs/configuration.md) | Every setting and command, tuning the classifier, checking local answers |
| [Benchmarks](docs/benchmarks.md) | Routing accuracy, measured cost, latency, and how to rerun them |
| [Development](docs/development.md) | Tests, retraining the classifier, project structure, version history |
| [Specification](SPEC.md) | Exact behaviour, and what stays stable within 1.x |

## Roadmap

Version 1.0 shipped, and the project follows semantic versioning. Coming in the next release, opt-in and unproven: [sending weak local answers up to the cloud](docs/configuration.md#sending-weak-answers-up) (not streamed ones). Being explored, opt-in only: a classifier trained on whole conversations, and a semantic cache.

Not planned: a UI inside the binary, provider translation, multi-tenant auth and quotas, Prometheus endpoints, built-in log rotation.

## Contributing

Issues and pull requests are welcome. The [development guide](docs/development.md) has the one command that checks the Rust code, offline.

Built by [@Yashwardhan-rao](https://github.com/Yashwardhan-rao).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option. Unless you state otherwise, any contribution you submit for inclusion in this project is dual licensed the same way, with no additional terms or conditions.
