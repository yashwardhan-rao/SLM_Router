# Research: how to tell which questions a local model will get wrong (2026-12-25)

**Goal.** Fewer hard questions answered badly by the local model, on a basic laptop: CPU only, 8–16 GB of RAM.

**Recommendation.** Stop trying to guess difficulty from the question alone. Let the local model answer, then check the *answer*, and send the request to the cloud when the check doubts it. When qwen3.5:4b checked its own complete answers it scored AUC 0.78 on exam questions and 0.83 on maths. On 200 everyday prompts it scored 0.77, while its token confidence fell to 0.58. The check needs no new model, download or dependency.

**Still open.** We have not measured how often the cloud fixes an answer the check sends up, and every test was a single question. Step 0 below is done and passed; step 1 (log only) is next.

AUC is the chance that a wrong answer gets a higher "this is wrong" score than a right one: 0.50 is a coin flip, 1.00 is perfect.

## Three different questions

| Question | Useful for routing? |
| :--- | :--- |
| Do *people* find it hard? | Barely. Human difficulty only partly matches what models fail at ([1], [2]). |
| Will *this local model* get it wrong? | Yes. This is what we measure. |
| Would the *cloud* do better? | This is the real target. In SPROUT, GPT-4o also failed 23% of the questions llama3.2:1b failed, so not every local failure is worth sending up. |

## How people classify difficulty

Published numbers use different tasks and metrics, so compare them only loosely. "Ours" means measured in this repo.

| Method | How it works | Laptop cost | Evidence | Fit here |
| :--- | :--- | :--- | :--- | :--- |
| Rules: length, keywords | Count tokens, match words | About 0 | Ours: length 0.49 on Dolly, 0.64 on GSM8K | Already in Rule 5; keep as guard rails |
| Word features + logistic regression | Weighted words and letter groups | About 30 µs | Ours: 0.50 on Dolly; 0.86 on traffic like its training data | Already shipped; needs your own labels |
| Embeddings + linear or nearest neighbours | Turn the prompt into a vector, compare with graded ones | 25 ms and 389 MB with nomic-embed-text; a static model such as potion is about 30 MB | Ours: 0.57–0.60. Published: mostly near chance ([3]); simple kNN matches complex routers ([4], [5]) | Little gain for its cost |
| Trained router models (RouteLLM, Hybrid LLM, ModernBERT) | A small network predicts which model wins | 150 MB to 1.1 GB | RouteLLM is near random off its training domain ([6]); 21 routers cluster together, 10–30 points below ideal ([5]) | None is verified for "this 4B model will fail" |
| Ready-made complexity classifiers (NVIDIA and others) | Rate a prompt easy, medium or hard | 150–735 MB | They predict human or LLM ratings, not failures ([7]) | No |
| Ask an LLM to judge the *question* | "Will a small model get this right?" | 1.2–1.4 s | Ours: 0.60 on Dolly, 0.73 on GSM8K | Weak, and slows every request |
| Item response theory, Elo | Score questions by who gets them right | Tiny | Needs about 100 people, or many models, per question ([8], [9]) | No: every prompt is new |
| School-style scales (Bloom, Webb), exam-difficulty contests | People or a model rate the thinking level | Varies | The best BEA 2024 entry beat "guess the average" by about 4% ([10]) | No |
| Hidden-state probes | Read the model's internal activations | Tiny | 0.75–0.78 on 1B/3B maths ([11]) | We found no way to reach them through Ollama |
| **Token confidence of the answer** | Average probability of the words it wrote | About 0 | Ours: 0.57 to 0.83. Published: 0.63–0.73 ([11]) | Good on exams and maths, weak on everyday prompts (0.58) |
| Ask several times and compare | Disagreement means doubt | 2–10 extra answers | 0.75–0.79 with 5 samples ([12]) | Too slow on a CPU |
| **Check the answer** (cascade; compare FrugalGPT [13], AutoMix [14]) | Answer first, then "is this correct?" | About 3 s after a 10 s answer | Ours: 0.77–0.89 for qwen3.5:4b checking itself; 0.49–0.56 for llama3.2:1b | **Recommended**, with a 4B model |
| Bandits (learn from feedback) | Try a model, learn from the reward | Tiny | Studies use thousands of queries ([15]) | One user has too few |

## What we measured

Each script was committed before its first run with the pass mark fixed (AUC of at least 0.65, 95% interval above 0.50), except `followup_check.py`, which is exploratory. "Caught" is the share of wrong answers flagged while 70% of the right ones stay local; chance is 30%.

### 1. More labels do not rescue a question-only classifier (`scripts/sprout_spike.py`)

We retrained the shipped classifier on 30,968 real grades of llama3.2:1b from the public SPROUT dataset.

| Tested on | Retrained classifier | nomic embeddings |
| :--- | ---: | ---: |
| Held-out prompts from the same source (OpenHermes) | 0.86 | 0.85 |
| **Our own graded Dolly prompts** | **0.50 (0.45–0.56)** | **0.57 (0.51–0.63)** |

The method learns the traffic it is trained on and does not carry over. Within OpenHermes, 100 labels gave 0.77, 300 gave 0.81 and 10,000 gave 0.86. OpenHermes mixes several kinds of prompt, so part of that is recognising the kind. On Dolly, training on about 290 of its own grades reached only 0.53. So own-traffic training may help, but has to prove itself for each user.

### 2. Checking the answer works, if the checker is good enough

| Who answers | Who checks | Dolly (everyday) | GSM8K (maths) | MMLU-Pro (exams) |
| :--- | :--- | ---: | ---: | ---: |
| llama3.2:1b | itself | 0.56 | 0.49 | – |
| llama3.2:1b | qwen3.5:4b | **0.84** | **0.84** | – |
| llama3.2:3b | qwen3.5:4b | – | 0.76 | – |
| **qwen3.5:4b** | **itself** | **0.77 (0.69–0.84)** | **0.83 (0.70–0.94)** | **0.89 (0.84–0.93)** |
| qwen3.5:4b | phi4-mini | – | 0.67 | 0.69 |

- **Read the 0.89 as 0.78.** 44 of the 82 wrong MMLU-Pro answers were simply cut off at our 1,500-token limit, which `finish_reason: "length"` reveals for free. Without cut-off answers the self-check scores **0.78 (0.69–0.87)**.
- A 1B model cannot check itself. A checker from another family was worse than self-checking.
- GSM8K had only 15 wrong answers, so its interval is wide.

### 3. Token confidence is about as good on exams and maths, and free

| Signal, qwen3.5:4b's answers | MMLU-Pro | MMLU-Pro, uncut | GSM8K |
| :--- | ---: | ---: | ---: |
| First 32 tokens | 0.62 | 0.71 | 0.69 |
| Whole answer | 0.70 | 0.83 | 0.79 |
| Least confident 10% of tokens | 0.71 | 0.84 | 0.78 |
| Self-check, for comparison | 0.89 | 0.78 | 0.83 |
| Answer length (control) | 0.73 | 0.44 | 0.63 |

The intervals overlap, so this data does not show that either one is better. Everyday prompts do: see section 6.

On llama3.2:1b's Dolly answers the first 32 tokens scored 0.62 and the whole answer 0.57: both miss the mark. Holding back the start of a stream is therefore not a reliable way to decide early.

### 4. What a cut-off does

| Cut-off on P("NO") | Set | Sent to the cloud | Wrong answers caught | Right answers sent up | Wrong among answers kept local |
| ---: | :--- | ---: | ---: | ---: | ---: |
| none (today) | MMLU-Pro | 0 of 200 | 0 of 82 | 0 of 118 | 41% |
| 0.2 | MMLU-Pro | 85 of 200 | 64 of 82 | 21 of 118 | 16% |
| 0.5 | MMLU-Pro | 58 of 200 | 53 of 82 | 5 of 118 | 20% |
| 0.2 | MMLU-Pro, uncut | 39 of 154 | 20 of 38 | 19 of 116 | 16% |
| 0.5 | MMLU-Pro, uncut | 12 of 154 | 9 of 38 | 3 of 116 | 20% |
| none (today) | GSM8K | 0 of 100 | 0 of 15 | 0 of 85 | 15% |
| 0.2 | GSM8K | 21 of 100 | 10 of 15 | 11 of 85 | 6% |
| 0.5 | GSM8K | 9 of 100 | 6 of 15 | 3 of 85 | 10% |

In the table above, qwen3.5:4b checks itself. Everyday prompts, where llama3.2:1b answers and qwen3.5:4b checks:

| Cut-off | Sent to the cloud | Wrong answers caught | Right answers sent up | Wrong among answers kept local |
| ---: | ---: | ---: | ---: | ---: |
| none (today) | 0 of 368 | 0 of 142 | 0 of 226 | 39% |
| 0.2 | 266 of 368 | 134 of 142 | 132 of 226 | 8% |
| 0.5 | 195 of 368 | 114 of 142 | 81 of 226 | 16% |
| 0.8 | 131 of 368 | 98 of 142 | 33 of 226 | 19% |

**A cut-off does not carry over between kinds of prompt.** At 0.5 the check sends up 4% of the right exam answers but 36% of the right everyday ones. The cut-offs were also read off the same data they are scored on.

### 5. Time without a GPU

4 threads of a Ryzen 5 7500X3D, model warm, five short prompts. That is a desktop chip; expect a basic laptop to be slower.

| Step | Time |
| :--- | ---: |
| qwen3.5:4b writes 150 tokens | about 9.6 s |
| Checks its answer, as a separate request | 2.8–3.0 s |
| Checks its answer, as the next chat turn | about 2.4 s, and less accurate on exams (0.85) |
| Judges the question before answering | 1.2–1.4 s |
| nomic-embed-text embeds the question | 25 ms p50, 43 ms p95 |

The check adds about 30% to a 150-token answer when the prompt is short, as these were (17–34 tokens). It re-reads the prompt as well as the answer, at very roughly 75 tokens a second here, so a 2,000-token prompt could add 25 s or more. It needs a size cap. The earlier write-up's 20 ms and 128 ms came from a GPU.

### 6. Everyday prompts: the self-check passes, token confidence does not (`scripts/everyday_check.py`)

qwen3.5:4b answered 200 random Dolly prompts and checked its own answers. gpt-oss-120b graded them against the human reference answers and decides the result: 46 were wrong. qwen3.8-27b graded the same answers as a second opinion.

| Signal | AUC (95% CI) | Wrong answers caught, 70% of right ones kept local |
| :--- | ---: | ---: |
| **Self-check** | **0.77 (0.69–0.84)** | **72%** |
| Token confidence, whole answer | 0.58 (0.49–0.67) | 41% |
| Token confidence, least confident 10% | 0.61 (0.52–0.70) | 41% |
| Token confidence, first 32 tokens | 0.58 (0.49–0.67) | 37% |
| Answer length (control) | 0.47 (0.39–0.56) | 17% |

| Cut-off on P("NO") | Sent to the cloud | Wrong answers caught | Right answers sent up | Wrong among answers kept local (95% CI) |
| ---: | ---: | ---: | ---: | ---: |
| none (today) | 0 of 200 | 0 of 46 | 0 of 154 | 23% (18–29%) |
| 0.2 | 85 of 200 | 33 of 46 | 52 of 154 | 11% (7–18%) |
| 0.5 | 43 of 200 | 22 of 46 | 21 of 154 | 15% (11–22%) |
| 0.8 | 17 of 200 | 12 of 46 | 5 of 154 | 19% (14–25%) |

- The cut-offs were chosen before this run, on other data.
- The two judges agreed on 86% of the answers (kappa 0.60). On the 173 they agreed on, the self-check scores 0.86 (0.78–0.93). Those are probably also the clearer cases.
- With qwen3.8-27b's grades alone it scores 0.87. That judge shares a family with the checker, so read it as the optimistic end.
- Only 3 answers were cut off, and leaving them out does not change the 0.77.

## Integration plan

`decide()` stays pure and unchanged. The check is a second stage, after a local tier answers and before the client sees anything.

**Step 0. Test it on everyday prompts. Done, passed (section 6).** The self-check clearly beat token confidence, so the plan keeps the separate check request and leaves the client's request and reply untouched.

**Step 1. `answer_check = "log"`, off by default.** After a local answer has been delivered, run the check in the background and log `check_score`. Nothing the user sees changes, and it covers streaming. The next request may wait about 3 s behind a running check, so skip the check when another request is in flight.

- New `src/app/check.rs`: builds the check request, reads `top_logprobs`, returns `Option<f32>`. The scoring is a pure function with its own tests.
- `src/logging.rs` and `src/app/telemetry.rs`: an optional `check_score` in the record.
- `src/config/`: the setting under `[routing]`, plus `answer_check_threshold`.

**Step 2. `answer_check = "escalate"`, for non-streamed replies.** In `src/app/dispatch.rs`, after `call_up` returns and before the session is pinned: if the reply is a 200 from a local tier and the score is over the threshold, call `next_up` and relay the higher tier's reply, logged with a new reason `answer_check`.

- **Privacy.** Only when `next_up` allows it. It takes the narrowed policy, so `local-only` and private or secret requests never reach a cloud tier. Forced requests must be excluded explicitly, as `call_up` does.
- **Single-turn requests only, at first.** Every test here was one question and one answer. A follow-up such as "why?" cannot be judged without its history, and checking with history is untested.
- **Skip** replies with tool calls, images in the request, empty content, `/v1/responses`, and answers cut off by the client's own `max_tokens`: the cloud would be cut off too. Also skip when prompt plus answer is over a size cap (say 1,000 tokens) or would not fit the tier's context, because a truncated check means nothing.
- **Fail safe.** If the check errors, times out, or says neither YES nor NO, relay the local answer. If the cloud call then fails, relay the local answer as well.
- **Bytes stay untouched.** The check is a separate request, so neither the client's request nor the relayed reply changes. Asking for `logprobs` on the client's own request would change both, which is another reason to prefer the self-check.
- **Pins.** An escalated turn pins the session to the cloud, like any hard turn.
- **Streaming** cannot be taken back once bytes are sent. Streams stay log-only; buffering the whole answer first would be a separate opt-in.
- **Thinking off.** Send `reasoning_effort: "none"` and `max_tokens: 1`, as tested.

**Step 3. Tune the cut-off on your own labels.** `label` and `calibrate` already exist. Teach `calibrate` to pick `answer_check_threshold` the way it picks `classifier_threshold`. 0.5 is a reasonable starting point on everyday prompts (section 6), but cut-offs do not carry over between kinds of prompt (section 4), so ship no default until step 1 has scores on real traffic.

**Step 4, optional. Retrain Rule 5 on your own traffic.** Once step 1 has scored a few hundred of your prompts, those scores can serve as noisy training labels, though only for prompts that stayed local. Swap in the retrained weights only if they beat the shipped ones on held-out prompts that you, not the check, have labelled. This is the only route to a 30 µs decision before the answer.

**Not worth building:** a bigger embedding model, a trained router model, a ready-made complexity classifier, sampling several answers, a second checker model (phi4-mini was worse than self-checking and is one more model to load).

## Limits

- The self-check was tested on single questions only, with one model that passed. Exams have clear answers; everyday grades are partly opinion, and 46 wrong answers is a small sample.
- "Wrong locally" is not "right in the cloud". We did not measure how often the cloud tier fixes an escalated answer.
- SPROUT states no licence. It was used for this experiment only; neither its data nor weights trained on it are in this repo.
- Paper figures were collected by research agents reading the sources, some from abstracts or charts and several from recent preprints. Check the original before quoting one.

## Rerun

`outcome_out/` (graded answers, caches) is not tracked. SPROUT is at huggingface.co/datasets/CARROT-LLM-Routing/SPROUT.

```
python scripts/answer_confidence.py
uv run --with pyarrow --with scikit-learn python scripts/sprout_spike.py SPROUT_DIR
uv run --with pyarrow python scripts/self_check.py SPROUT_DIR
uv run --with pyarrow python scripts/followup_check.py --sprout SPROUT_DIR
uv run --with pyarrow python scripts/followup_check.py --time
uv run --with pyarrow python scripts/everyday_check.py answer    # then grade --judge gpt-oss, grade --judge qwen, report
```

## Sources

[1]: https://arxiv.org/html/2511.04120
[2]: https://arxiv.org/html/2602.09924
[3]: https://arxiv.org/html/2502.14445
[4]: https://arxiv.org/html/2505.12601
[5]: https://arxiv.org/html/2606.07587
[6]: https://arxiv.org/html/2406.18665
[7]: https://huggingface.co/nvidia/prompt-task-and-complexity-classifier
[8]: https://www.fi.muni.cz/~xpelanek/publications/CAE-elo.pdf
[9]: https://arxiv.org/html/2506.01048v2
[10]: https://aclanthology.org/2024.bea-1.39.pdf
[11]: https://arxiv.org/html/2502.04428v1
[12]: https://arxiv.org/html/2608.23663
[13]: https://arxiv.org/abs/2305.05176
[14]: https://arxiv.org/abs/2310.12963
[15]: https://arxiv.org/html/2508.21141

[1] human difficulty vs model accuracy on maths · [2] predicting model failure from the prompt · [3] PredictaBoard · [4] kNN routing · [5] Routing Plateau, 21 routers · [6] RouteLLM · [7] NVIDIA complexity classifier · [8] Elo for question difficulty · [9] IRT-Router · [10] BEA 2024 shared task · [11] confidence of 1B/3B models · [12] self-consistency · [13] FrugalGPT · [14] AutoMix · [15] bandit routing (PILOT)
