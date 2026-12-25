# Experiment: a better difficulty classifier (2026-12-25)

**Question.** Can retrieval over graded prompts ("RAG"), or a small model acting as judge, spot the prompts the local model will get wrong better than the shipped Rule 5 classifier? The goal is fewer hard prompts answered locally.

**Result: no method reached the pass mark, so the router does not change.** Embeddings with real grades and the SLM judge both beat the shipped classifier on Dolly, but not by enough to rely on.

## Method

`scripts/difficulty_spike.py`, committed before its first run. The labels are llama3.2:1b's graded answers from `scripts/outcome_bench`: 368 Dolly prompts and 100 GSM8K prompts. Methods trained on these grades are scored out of fold (5 folds, 3 seeds). "Synthetic labels" are the 1,808 prompts the shipped classifier was trained on.

Pass mark, set in advance: Dolly AUC of at least 0.65 with its 95% interval above 0.50, and under 100 ms added per request. AUC 0.50 is a coin flip.

## Results

"Caught" is the share of local failures a method flags while 70% of the prompts the local model answers well stay local. Chance is 30%. It compares rankings; it is not a tuned threshold.

| Method | Dolly AUC (95% CI) | Dolly caught | GSM8K AUC (95% CI) | GSM8K caught |
| :--- | ---: | ---: | ---: | ---: |
| Prompt length | 0.49 (0.43–0.55) | 26% | 0.64 (0.53–0.75) | 56% |
| Shipped classifier | 0.50 (0.44–0.56) | 27% | 0.51 (0.40–0.63) | 37% |
| RAG, synthetic labels | 0.49 (0.43–0.55) | 23% | 0.48 (0.36–0.59) | 29% |
| Same model, real grades | 0.53 (0.48–0.59) | 34% | 0.44 (0.32–0.56) | 27% |
| RAG, real grades | 0.57 (0.51–0.63) | 38% | 0.41 (0.29–0.53) | 17% |
| Embeddings + logistic, real grades | 0.60 (0.55–0.66) | 38% | 0.42 (0.31–0.53) | 27% |
| SLM judge (qwen3.5:4b) | 0.60 (0.54–0.66) | 42% | 0.73 (0.63–0.83) | 60% |

Added time per request, warm, one at a time: embedding 20 ms p50 / 64 ms p95; SLM judge 128 ms p50 / 286 ms p95. The judge misses the time limit as well. The shipped classifier takes about 30 µs.

**Correction (2026-12-25):** the embedding and judge times were measured with both models on a GPU. CPU times, and the follow-up tests, are in [difficulty-routing-research.md](difficulty-routing-research.md).

## What it shows

- On Dolly the gain on the shipped classifier excludes zero for embeddings + logistic (+0.02 to +0.20) and the SLM judge (+0.02 to +0.19). For RAG it does not (-0.01 to +0.16).
- The synthetic labels carry no signal about these real failures, whichever method uses them.
- The SLM judge is the only method that beat the shipped classifier on both sets. Even so, it misses 58% of Dolly failures at this setting.

## Limits

- The grades are for llama3.2:1b. Other local models, such as qwen3.5:4b, fail on different prompts.
- The Dolly grades are noisy: two judges agreed on 50 of 64 rows. That lowers every AUC, so this means "not shown on these labels", not "cannot work".
- With shuffled labels the three trained methods scored 0.52, 0.48 and 0.41 on Dolly, not exactly 0.50. That is one shuffle, and it shows how far noise can move an AUC here.
- 100 GSM8K prompts from one kind of task are too few to train on, and a judge prompt was tried only once, as written.
- `outcome_out/` is not tracked, so rerunning needs the outcome benchmark's answers and grades first.
