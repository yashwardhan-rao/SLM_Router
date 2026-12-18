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

From [openai/grade-school-math](https://github.com/openai/grade-school-math) (GSM8K test set), under the MIT licence
reproduced at the end of this file. Source file sha256 `3730d312f6e3440559ace48831e51066acaca737f6eabec99bccb9e4b3c39d14`.
Changes made: rows were sampled (100); `question` became `prompt` (whitespace trimmed); `reference` is the number after `####` in `answer`,
with thousands commas removed; ids are `gsm8k-<line number in the source file>`.

Prompts overlapping the router's training or tuning prompts (word-bigram Jaccard 0.5 or more) were dropped, as were
Dolly rows over 6000 characters.

## GSM8K licence

```
MIT License

Copyright (c) 2021 OpenAI

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
