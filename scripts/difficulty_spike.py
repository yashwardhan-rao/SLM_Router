#!/usr/bin/env python3
"""Experiment: which difficulty classifier best predicts that the local model's answer will FAIL?

    python scripts/difficulty_spike.py     # needs Ollama, nomic-embed-text, qwen3.5:4b and outcome_out/

Offline only: the router does not use this. Labels are llama3.2:1b's graded answers from outcome_bench.
Everything below is fixed before the first run. Dolly decides; GSM8K is secondary and never pooled with it.
Pass mark: Dolly AUC >= 0.65 with its 95% CI above 0.50, and under 100 ms added per request.
Headline: share of failures caught while 70% of the prompts the local model answers well stay local (chance: 30%).
Embeddings and judge scores are cached in outcome_out/spike_*.jsonl; delete those to redo them.
"""
import json
import math
import random
import time
import urllib.request

import train
from outcome_bench import common as c

OUT = c.ROOT / "outcome_out"
EMBED, JUDGE = "nomic-embed-text", "qwen3.5:4b"
K, FOLDS, SEEDS, KEEP, BOOTS = 15, 5, (1, 2, 3), 0.70, 1000
ASK = ("A small 1B-parameter language model (llama3.2:1b) will be given the request below, with no tools and no "
       "internet. Will its answer be correct and complete? Do not answer the request itself. "
       "Reply with one word, YES or NO.\n\n<request>\n{}\n</request>")


def ollama(path, body):
    req = urllib.request.Request("http://127.0.0.1:11434/api/" + path, json.dumps(body).encode(),
                                 {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return json.load(r)


def embed(texts):
    return ollama("embed", {"model": EMBED, "truncate": False, "keep_alive": "10m",
                            "input": ["classification: " + t for t in texts]})["embeddings"]


def judge(prompt):
    """P(NO), the judge's belief that the 1B model fails, from its first-token probabilities."""
    r = ollama("chat", {"model": JUDGE, "stream": False, "think": False, "logprobs": True, "top_logprobs": 20,
                        "keep_alive": "10m", "options": {"num_predict": 1, "temperature": 0, "num_ctx": 4096},
                        "messages": [{"role": "user", "content": ASK.format(prompt)}]})
    p = {"YES": 0.0, "NO": 0.0}
    for t in r["logprobs"][0]["top_logprobs"]:
        word = t["token"].strip().upper()
        if word in p:
            p[word] += math.exp(t["logprob"])
    if not sum(p.values()):
        raise SystemExit("judge gave neither YES nor NO")
    return p["NO"] / sum(p.values())


def cached(name, rows, run, batch):
    path = OUT / f"spike_{name}.jsonl"
    have = c.load_last(path)
    todo = [r for r in rows if r["id"] not in have]
    for i in range(0, len(todo), batch):
        part = todo[i:i + batch]
        for r, v in zip(part, run([r["prompt"] for r in part]), strict=True):
            have[r["id"]] = {"id": r["id"], "v": v}
            c.append(path, have[r["id"]])
    return [have[r["id"]]["v"] for r in rows]


def dot(a, b):
    return sum(map(float.__mul__, a, b))


def knn(train_x, train_y, x):
    """Similarity-weighted share of failures among the K most similar labelled prompts."""
    near = sorted(((dot(t, x), y) for t, y in zip(train_x, train_y)), reverse=True)[:K]
    return sum(s * y for s, y in near) / sum(s for s, _ in near)


def fit_dense(xs, ys, epochs=30, l2=1e-3):
    """Logistic regression by SGD on centred embeddings; returns a scorer."""
    mean = [sum(col) / len(xs) for col in zip(*xs)]
    xs = [[a - m for a, m in zip(x, mean)] for x in xs]
    w, b, order, rng = [0.0] * len(mean), 0.0, list(range(len(xs))), random.Random(0)
    for ep in range(epochs):
        rng.shuffle(order)
        lr = 1 / (1 + ep)
        for i in order:
            g = 1 / (1 + math.exp(-(dot(w, xs[i]) + b))) - ys[i]
            w = [wj - lr * (g * xj + l2 * wj) for wj, xj in zip(w, xs[i])]
            b -= lr * g
    return lambda x: dot(w, [a - m for a, m in zip(x, mean)]) + b


def out_of_fold(rows, ys, fit):
    """Mean out-of-fold score over SEEDS, folds stratified by source and grade; fit(train ids) -> scorer(i)."""
    total = [0.0] * len(rows)
    for seed in SEEDS:
        order = list(range(len(rows)))
        random.Random(seed).shuffle(order)
        order.sort(key=lambda i: (rows[i]["source"], ys[i]))
        for f in range(FOLDS):
            scorer = fit([i for n, i in enumerate(order) if n % FOLDS != f])
            for i in order[f::FOLDS]:
                total[i] += scorer(i) / len(SEEDS)
    return total


def auc(s, y):
    bad, ok = [a for a, b in zip(s, y) if b], [a for a, b in zip(s, y) if not b]
    return sum((a > b) + 0.5 * (a == b) for a in bad for b in ok) / (len(bad) * len(ok))


def caught(s, y):
    """Share of failures scoring above the KEEP quantile of the prompts the local model answers well."""
    ok = sorted(a for a, b in zip(s, y) if not b)
    cut = ok[math.ceil(KEEP * len(ok)) - 1]
    bad = [a for a, b in zip(s, y) if b]
    return sum(a > cut for a in bad) / len(bad)


def report(title, arms, y):
    print(f"\n{title}: {sum(y)} failed, {len(y) - sum(y)} passed\n")
    print(f"| Method | AUC (95% CI) | AUC gain on shipped (95% CI) | Failures caught, {KEEP:.0%} of good kept local |")
    print("| :--- | ---: | ---: | ---: |")
    rng, bad, ok = random.Random(c.SEED), [i for i, v in enumerate(y) if v], [i for i, v in enumerate(y) if not v]
    draws = [rng.choices(bad, k=len(bad)) + rng.choices(ok, k=len(ok)) for _ in range(BOOTS)]
    ys = [1] * len(bad) + [0] * len(ok)
    boot = {n: [auc([s[i] for i in d], ys) for d in draws] for n, s in arms.items()}
    span = lambda v: "{:+.2f} to {:+.2f}".format(*(sorted(v)[int(q * BOOTS)] for q in (0.025, 0.975)))
    for n, s in arms.items():
        gain = [a - b for a, b in zip(boot[n], boot["shipped classifier"])]
        print(f"| {n} | {auc(s, y):.2f} ({span(boot[n]).replace('+', '')}) | {span(gain)} | {caught(s, y):.0%} |")


def latency(name, run, prompts):
    run(prompts[0])  # warm
    ms = []
    for p in prompts:
        t = time.perf_counter()
        run(p)
        ms.append((time.perf_counter() - t) * 1000)
    ms.sort()
    print(f"{name}: p50 {ms[len(ms) // 2]:.0f} ms, p95 {ms[int(len(ms) * 0.95)]:.0f} ms ({len(ms)} warm requests, one at a time)")


def main():
    grades, routes = c.load_last(OUT / "grades_llama1b.jsonl"), c.load_last(OUT / "routes_slm-router.example.jsonl")
    rows = [r for r in c.bench_rows() if grades.get(r["id"], {}).get("grade") in ("PASS", "FAIL")]
    y = [int(grades[r["id"]]["grade"] == "FAIL") for r in rows]
    old = c.read_jsonl(c.ROOT / "data" / "rule5_prompts.jsonl")
    old_label = c.load_last(c.ROOT / "data" / "rule5_labels.jsonl")
    old_y = [int(old_label[r["id"]]["label"] == "cloud") for r in old]
    emb = cached("embed_bench", rows, embed, 32)
    old_emb = cached("embed_synthetic", old, embed, 32)
    says_no = cached("judge", rows, lambda ps: [judge(p) for p in ps], 1)
    feats = [train.featurize(r["prompt"]) for r in rows]

    def learned(ys):
        def hashed(ids):
            m = train.fit([feats[i] for i in ids], [ys[i] for i in ids], 1e-5, 10)
            return lambda i: train.score(m, feats[i])

        def near(ids):
            tx, ty = [emb[i] for i in ids], [ys[i] for i in ids]
            return lambda i: knn(tx, ty, emb[i])

        def dense(ids):
            f = fit_dense([emb[i] for i in ids], [ys[i] for i in ids])
            return lambda i: f(emb[i])
        return {"same model, real grades": out_of_fold(rows, ys, hashed),
                "RAG (nearest prompts), real grades": out_of_fold(rows, ys, near),
                "embeddings + logistic, real grades": out_of_fold(rows, ys, dense)}

    arms = {"prompt length": [len(r["prompt"]) for r in rows],
            "shipped classifier": [routes[r["id"]]["classifier_score"] for r in rows],
            "RAG (nearest prompts), synthetic labels": [knn(old_emb, old_y, e) for e in emb],
            **learned(y), "SLM judge (qwen3.5:4b)": says_no}
    for source in ("dolly", "gsm8k"):
        ids = [i for i, r in enumerate(rows) if r["source"] == source]
        report(source, {n: [s[i] for i in ids] for n, s in arms.items()}, [y[i] for i in ids])

    dolly = [i for i, r in enumerate(rows) if r["source"] == "dolly"]
    fake = y[:]
    random.Random(c.SEED).shuffle(fake)
    print("\nSelf-check, shuffled labels (expect about 0.50): " + ", ".join(
        f"{auc([s[i] for i in dolly], [fake[i] for i in dolly]):.2f}" for s in learned(fake).values()))
    some = [r["prompt"] for r in random.Random(c.SEED).sample(rows, 60)]
    latency("embedding", lambda p: embed([p]), some)
    latency("SLM judge", judge, some)


if __name__ == "__main__":
    assert auc([1, 2, 3, 4], [0, 0, 1, 1]) == 1 and auc([1, 1], [0, 1]) == 0.5
    assert caught(list(range(10)) + [99, 0], [0] * 10 + [1, 1]) == 0.5
    main()
