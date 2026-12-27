# Benchmarks

[← README](../README.md)

## Routing benchmark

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
  - Routing latency is the median, over prompts, of the median of 11 runs. A run covers feature extraction, the private-content check, the routing decision and the logged classifier score, on a Ryzen 5 7500X3D.
- **Results.**
  - The trade-off in one line: SLM_Router keeps the most traffic local (63.3%), but it also keeps 26.7% of the `cloud` prompts local, so about one hard prompt in four gets the small model's answer. The out-of-sample length cutoff keeps none local, at 79.2% accuracy against the router's 86.7%. Once misroutes are charged back, the router saves 49.6%: well above that cutoff's 28.8%, and about the same as the 48.7% of a cutoff tuned on this very dataset.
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

**What these numbers rest on.** Only the first subsection below was measured against a paid cloud provider (Groq). The other live runs use `qwen2.5-coder:7b` on Ollama as a stand-in cloud, the dollar figures use listed or placeholder prices, and the routing benchmark assumes 300 output tokens per request. They show how the router routes and what it would save at those prices, not a measured bill.

### v0.9.0-rc.2: first measured bill (Groq)

One `scripts/eval.py --log slm-router.jsonl --pace 2.5` run on 2026-11-28: `llama3.2:1b` on Ollama as local, Groq `openai/gpt-oss-120b` as cloud at its listed $0.15 / $0.60 per million tokens, 160 requests (chat and responses, plain and streamed).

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
