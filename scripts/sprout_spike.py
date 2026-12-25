#!/usr/bin/env python3
"""Experiment: does the shipped Rule 5 classifier work once it is trained on thousands of REAL failures?

    uv run --with pyarrow --with scikit-learn python scripts/sprout_spike.py SPROUT_DIR --out OUTCOME_OUT

SPROUT_DIR holds train-*.parquet and test-*.parquet from huggingface.co/datasets/CARROT-LLM-Routing/SPROUT: judge
scores for llama3.2:1b on about 31k training prompts. The dataset states no licence, so it is for this experiment
only: do not commit it, and do not ship weights trained on it. Offline; the router does not use this.
Fixed before the first run:
- Label: llama3.2:1b's score is below 0.5. Primary arm: the router's own features, trained on all of SPROUT train.
- Decides: our own graded Dolly answers, which no arm trains on. Same pass mark: AUC >= 0.65, 95% CI above 0.50.
- Secondary: OpenHermes only (ordinary instructions); nomic embeddings; SPROUT test AUC inside each source, because
  a pooled AUC mostly rewards recognising the source; a learning curve on OpenHermes.
"""
import argparse
import pathlib
import random

import numpy as np
import pyarrow.parquet as pq
from scipy.sparse import csr_matrix
from sklearn.linear_model import LogisticRegressionCV
from sklearn.metrics import roc_auc_score

import answer_confidence as ac
import difficulty_spike as d
import features as fx
import train
from outcome_bench import common as c

WEAK, STRONG, CHAT = "wxai-llama-3-2-1b-instruct", "openai-gpt-4o", "openhermes/teknium"


def load(folder, split):
    rows = []
    for f in sorted(folder.glob(f"{split}-*.parquet")):
        t = pq.read_table(f, columns=["dataset", "prompt", f"{WEAK}.score", f"{STRONG}.score"]).flatten()
        for src, prompt, weak, strong in zip(*(col.to_pylist() for col in t.columns)):
            if weak is not None and strong is not None:
                rows.append({"source": src, "prompt": prompt, "fail": int(weak < .5), "strong_fail": int(strong < .5)})
    return rows


def hashed(prompts):
    """The router's features exactly: buckets scaled by 1/sqrt(active), then the 4 dense values."""
    at, col, val = [0], [], []
    for p in prompts:
        bs, dense = train.featurize(p)
        col += [*bs, *range(fx.BUCKETS, fx.BUCKETS + 4)]
        val += [1 / max(1, len(bs)) ** .5] * len(bs) + list(dense)
        at.append(len(col))
    return csr_matrix((val, col, at), shape=(len(prompts), fx.BUCKETS + 4))


def embedded(prompts, cache):
    if cache.exists():
        got = np.load(cache)
        if len(got) == len(prompts):
            return got
    out = []
    for i in range(0, len(prompts), 64):
        out += d.ollama("embed", {"model": d.EMBED, "truncate": True, "keep_alive": "10m",
                                  "input": ["classification: " + p[:6000] for p in prompts[i:i + 64]]})["embeddings"]
        if i % 6400 == 0:
            print(f"embedded {i}/{len(prompts)}", flush=True)
    np.save(cache, np.array(out, dtype=np.float32))
    return np.load(cache)


def fit(x, y):
    """L2 logistic regression; strength picked by 3-fold AUC inside the training rows."""
    return LogisticRegressionCV(Cs=[.03, .1, .3, 1, 3, 10], cv=3, scoring="roc_auc", max_iter=2000).fit(x, y)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("sprout", type=pathlib.Path)
    ap.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out")
    a = ap.parse_args()
    grades = c.load_last(a.out / "grades_llama1b.jsonl")
    ours = [r for r in c.bench_rows() if grades.get(r["id"], {}).get("grade") in ("PASS", "FAIL")]
    y_ours = np.array([int(grades[r["id"]]["grade"] == "FAIL") for r in ours])
    held = {" ".join(r["prompt"].split()).lower() for r in ours}
    tr = [r for r in load(a.sprout, "train") if " ".join(r["prompt"].split()).lower() not in held]
    te = load(a.sprout, "test")
    y, y_te = (np.array([r["fail"] for r in rows]) for rows in (tr, te))
    chat, chat_te = (np.array([r["source"] == CHAT for r in rows]) for rows in (tr, te))
    both = sum(r["strong_fail"] for r in te if r["fail"]) / y_te.sum()
    print(f"train {len(tr)} ({y.mean():.0%} fail), test {len(te)}; {STRONG} also fails {both:.0%} of the 1B model's failures "
          f"({sum(r['strong_fail'] for r in te if r['fail'] and r['source'] == CHAT) / y_te[chat_te].sum():.0%} on OpenHermes)")

    texts = [[r["prompt"] for r in rows] for rows in (tr, te, ours)]
    views = {"router features": [hashed(t) for t in texts],
             "nomic embeddings": [embedded(t, a.sprout / f"emb_{n}.npy") for t, n in zip(texts, ("tr", "te", "ours"))]}
    arms, inside = {"prompt length": [len(p) for p in texts[2]]}, {}
    for name, (x, x_te, x_ours) in views.items():
        for data, mask in (("all of SPROUT", np.ones(len(tr), bool)), ("OpenHermes only", chat)):
            m = fit(x[mask], y[mask])
            label = ("PRIMARY: " if not arms.keys() - {"prompt length"} else "") + f"{name}, {data}"
            arms[label], inside[label] = list(m.decision_function(x_ours)), m.decision_function(x_te)
            print("fitted", label, flush=True)
    for source in ("dolly", "gsm8k"):
        ids = [i for i, r in enumerate(ours) if r["source"] == source]
        ac.table(f"Our own {source} grades", {n: [s[i] for i in ids] for n, s in arms.items()}, [int(y_ours[i]) for i in ids])

    big = [s for s in dict.fromkeys(r["source"] for r in te) if sum(r["source"] == s for r in te) >= 300]
    print("\nSPROUT test, AUC\n\n| Arm | pooled | " + " | ".join(big) + " |\n| :--- |" + " ---: |" * (len(big) + 1))
    inside["prompt length"] = np.array([len(p) for p in texts[1]])
    for n, s in inside.items():
        cells = [roc_auc_score(y_te, s)]
        for src in big:
            k = np.array([r["source"] == src for r in te])
            cells.append(roc_auc_score(y_te[k], s[k]))
        print(f"| {n} | " + " | ".join(f"{v:.2f}" for v in cells) + " |")

    print("\nOpenHermes learning curve, mean AUC of 3 draws: router features / nomic embeddings")
    pool = np.flatnonzero(chat)
    for n in (100, 300, 1000, 3000, 10000):
        got = []
        for x, x_te, _ in views.values():
            picks = [np.array(random.Random(s).sample(list(pool), n)) for s in range(3)]
            got.append(np.mean([roc_auc_score(y_te[chat_te], fit(x[k], y[k]).decision_function(x_te[chat_te])) for k in picks]))
        print(f"{n:>6} labels: {got[0]:.2f} / {got[1]:.2f}", flush=True)


if __name__ == "__main__":
    main()
