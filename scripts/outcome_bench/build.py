"""build: a seeded, stratified sample of Dolly and GSM8K prompts, free of overlap with training and tuning data."""
import json
import random
import sys

import routing_bench as rb

from . import common as c

SHA = {"dolly": "2df9083338b4abd6bceb5635764dab5d833b393b55759dffb0959b6fcbf794ec",
       "gsm8k": "3730d312f6e3440559ace48831e51066acaca737f6eabec99bccb9e4b3c39d14"}
DEV_SHARE = 0.4
LICENSE_TEXT = """# Licence and attribution for `outcome_bench.jsonl`

This file is a **sample** of two public datasets, drawn with seed {seed} by `scripts/outcome_bench build`.
The rest of this repository's licence does **not** apply to this file; the terms below do.

## Dolly rows (`source: "dolly"`): CC-BY-SA-3.0

From [databricks-dolly-15k](https://huggingface.co/datasets/databricks/databricks-dolly-15k) by Databricks, licensed
[CC-BY-SA-3.0](https://creativecommons.org/licenses/by-sa/3.0/). Source file sha256 `{dolly}`.
Changes made: rows were sampled (50 per category, 8 categories); `instruction` and, when non-empty, `context` were
joined as `instruction + "\\n\\n" + context` into `prompt`; `response` was renamed `reference`; rows were given ids
(`dolly-<line number in the source file>`) and a dev/test split. Leading and trailing whitespace was trimmed; text is otherwise unchanged. These rows remain
under CC-BY-SA-3.0: share any adaptation under the same licence.

## GSM8K rows (`source: "gsm8k"`): MIT

From [openai/grade-school-math](https://github.com/openai/grade-school-math) (GSM8K test set), under the MIT licence
reproduced at the end of this file. Source file sha256 `{gsm8k}`.
Changes made: rows were sampled (100); `question` became `prompt` (whitespace trimmed); `reference` is the number after `####` in `answer`,
with thousands commas removed; ids are `gsm8k-<line number in the source file>`.

Prompts overlapping the router's training or tuning prompts (word-bigram Jaccard 0.5 or more) were dropped, as were
Dolly rows over {max_chars} characters.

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
"""


def candidates(dolly, gsm8k, max_chars):
    """{stratum: [row, ...]} in source order, with only usable rows."""
    out = {}
    for line, r in dolly:
        prompt = r["instruction"].strip() + ("\n\n" + r["context"].strip() if r.get("context", "").strip() else "")
        if r["instruction"].strip() and r["response"].strip() and len(prompt) <= max_chars:
            out.setdefault(r["category"], []).append({"id": f"dolly-{line}", "source": "dolly", "category": r["category"],
                                                      "prompt": prompt, "reference": r["response"].strip()})
    for line, r in gsm8k:
        ref = r["answer"].split("####")[-1].strip().replace(",", "")
        try:
            float(ref)
        except ValueError:
            continue
        out.setdefault("gsm8k", []).append({"id": f"gsm8k-{line}", "source": "gsm8k", "category": "gsm8k",
                                            "prompt": r["question"].strip(), "reference": ref})
    return out


def sample(cands, forbidden, seed, per_dolly=50, n_gsm=100):
    """Rows with split set, plus the max Jaccard of any kept prompt against `forbidden` bigram sets."""
    rows, worst, seen = [], 0.0, set()
    for stratum in sorted(cands):
        pool = list(cands[stratum])
        random.Random(f"{seed}-pick-{stratum}").shuffle(pool)
        kept = []
        for r in pool:
            if len(kept) == (n_gsm if stratum == "gsm8k" else per_dolly):
                break
            g = rb.bigrams(r["prompt"])
            j = max((len(g & s) / len(g | s) for s in forbidden), default=0.0)
            if j >= 0.5 or r["prompt"] in seen:
                continue
            seen.add(r["prompt"])
            worst = max(worst, j)
            kept.append(r)
        random.Random(f"{seed}-split-{stratum}").shuffle(kept)
        n_dev = round(DEV_SHARE * len(kept))
        for i, r in enumerate(kept):
            rows.append({**{k: r[k] for k in ("id", "source", "category")}, "split": "dev" if i < n_dev else "test",
                         "prompt": r["prompt"], "reference": r["reference"]})
    rows.sort(key=lambda r: (r["category"], int(r["id"].rsplit("-", 1)[1])))
    return rows, worst


def forbidden_bigrams():
    train = [r["prompt"] for r in c.read_jsonl(c.ROOT / "data" / "rule5_prompts.jsonl")]
    texts = train + [r["prompt"] for name in ("routing_bench", "routing_eval")
                     for r in json.loads((c.ROOT / "tests" / "fixtures" / f"{name}.json").read_text("utf-8"))]
    return [rb.bigrams(t) for t in texts]


def load_source(path, name):
    if c.sha256(path) != SHA[name]:
        sys.exit(f"{path}: sha256 does not match the expected {name} file ({SHA[name]}); refusing to read it")
    return [(i, json.loads(l)) for i, l in enumerate(open(path, encoding="utf-8"), 1) if l.strip()]


def run(args):
    cands = candidates(load_source(args.dolly, "dolly"), load_source(args.gsm8k, "gsm8k"), args.max_chars)
    rows, worst = sample(cands, forbidden_bigrams(), c.SEED)
    c.write_text(c.FIXTURE, "".join(c.dumps(r) + "\n" for r in rows))
    c.write_text(c.LICENSE, LICENSE_TEXT.format(seed=c.SEED, max_chars=args.max_chars, **{k: v for k, v in SHA.items()}))
    for cat in dict.fromkeys(r["category"] for r in rows):
        part = [r for r in rows if r["category"] == cat]
        print(f"{cat:22} {len(part):4}  dev {sum(r['split'] == 'dev' for r in part):3}  test {sum(r['split'] == 'test' for r in part):3}")
    print(f"total {len(rows)} (dev {sum(r['split'] == 'dev' for r in rows)}, test {sum(r['split'] == 'test' for r in rows)}); "
          f"max word-bigram Jaccard against training/tuning/bench prompts: {worst:.3f}")
