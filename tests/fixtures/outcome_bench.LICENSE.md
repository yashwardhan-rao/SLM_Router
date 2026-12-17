# Licence and attribution for `outcome_bench.jsonl`

This file is a **sample** of two public datasets, drawn with seed 20261217 by `scripts/outcome_bench build`.
The rest of this repository's licence does **not** apply to this file; the terms below do.

## Dolly rows (`source: "dolly"`): CC-BY-SA-3.0

From [databricks-dolly-15k](https://huggingface.co/datasets/databricks/databricks-dolly-15k) by Databricks, licensed
[CC-BY-SA-3.0](https://creativecommons.org/licenses/by-sa/3.0/). Source file sha256 `2df9083338b4abd6bceb5635764dab5d833b393b55759dffb0959b6fcbf794ec`.
Changes made: rows were sampled (50 per category, 8 categories); `instruction` and, when non-empty, `context` were
joined as `instruction + "\n\n" + context` into `prompt`; `response` was renamed `reference`; rows were given ids
(`dolly-<line number in the source file>`) and a dev/test split. Leading and trailing whitespace was trimmed; text is otherwise unchanged. These rows remain
under CC-BY-SA-3.0: share any adaptation under the same licence.

## GSM8K rows (`source: "gsm8k"`): MIT

From [openai/grade-school-math](https://github.com/openai/grade-school-math) (GSM8K test set), MIT licensed; the
copyright notice and full licence text are in that repository's LICENSE file. Source file sha256 `3730d312f6e3440559ace48831e51066acaca737f6eabec99bccb9e4b3c39d14`.
Changes made: rows were sampled (100); `question` became `prompt` (whitespace trimmed); `reference` is the number after `####` in `answer`,
with thousands commas removed; ids are `gsm8k-<line number in the source file>`.

Prompts overlapping the router's training or tuning prompts (word-bigram Jaccard 0.5 or more) were dropped, as were
Dolly rows over 6000 characters.
