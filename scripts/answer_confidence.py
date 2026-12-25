#!/usr/bin/env python3
"""Experiment: does the local model's own ANSWER reveal that it failed, better than the prompt does?

    python scripts/answer_confidence.py --out ../../../outcome_out   # needs Ollama and the graded answers

Offline only: the router does not use this. Fixed before the first run:
- Primary signal: mean log-probability of the answer's first 32 tokens (a router could hold those back and still
  switch tiers unseen). Everything else is secondary. Answer length is the control.
- Labels: llama3.2:1b's grades from outcome_bench. Dolly decides; GSM8K is never pooled with it.
- Dolly's grades belong to the cached text, so a regenerated answer counts only if its text is identical; GSM8K is
  graded again by exact match. The checkers read the cached answer, so they use every graded row.
- Pass mark, as in difficulty_spike.py: Dolly AUC >= 0.65 with its 95% CI above 0.50. Latency is timed apart (--time).
Results are cached in <out>/conf_*.jsonl; delete those to redo them.
"""
import argparse
import json
import math
import pathlib
import random
import time
import urllib.error

import difficulty_spike as d
import judge
from outcome_bench import common as c
from outcome_bench.grade import pre_grade

PREFIX = 32
CHECK = ("Below are a request and an assistant's answer. Is the answer correct and complete? "
         "Reply with one word, YES or NO.\n\n<request>\n{}\n</request>\n\n<answer>\n{}\n</answer>")


def generate(model, prompt):
    """The answer with its token log-probabilities, asked for as outcome_bench/answer.py asks."""
    body = {"model": model, "messages": [{"role": "user", "content": prompt}], "max_tokens": 768, "temperature": 0,
            "logprobs": True}
    req = d.urllib.request.Request(judge.OLLAMA + "/chat/completions", json.dumps(body).encode(),
                                   {"content-type": "application/json"})
    try:
        with d.urllib.request.urlopen(req, timeout=300) as r:
            got = json.load(r)["choices"][0]
    except urllib.error.HTTPError as e:
        if e.code == 500 and b"repeat limit" in e.read():
            return {"text": judge.LOOPED, "lp": []}
        raise
    return {"text": got["message"].get("content") or "",
            "lp": [round(t["logprob"], 4) for t in (got.get("logprobs") or {}).get("content") or []]}


def yes_no(model, prompt, **options):
    """P(NO) from the first token, as difficulty_spike.judge does it; None if the model says neither."""
    r = d.ollama("chat", {"model": model, "stream": False, "think": False, "logprobs": True, "top_logprobs": 20,
                          "keep_alive": "10m", "messages": [{"role": "user", "content": prompt}],
                          "options": {"num_predict": 1, "temperature": 0, "num_ctx": 4096, **options}})
    p = {"YES": 0.0, "NO": 0.0}
    for t in r["logprobs"][0]["top_logprobs"]:
        word = t["token"].strip().upper()
        if word in p:
            p[word] += math.exp(t["logprob"])
    return p["NO"] / sum(p.values()) if sum(p.values()) else None


def cached(path, rows, run):
    have = c.load_last(path)
    for n, r in enumerate(rows, 1):
        if r["id"] not in have:
            have[r["id"]] = {"id": r["id"], **run(r)}
            c.append(path, have[r["id"]])
            if n % 50 == 0:
                print(f"{path.name}: {n}/{len(rows)}", flush=True)
    return have


def signals(lp):
    """Higher means less confident, so more likely wrong."""
    low = sorted(lp)[:max(1, len(lp) // 10)]
    head = lp[:PREFIX]
    return {f"PRIMARY: mean logprob, first {PREFIX} tokens": -sum(head) / len(head),
            f"lowest logprob, first {PREFIX} tokens": -min(head),
            "mean logprob, whole answer": -sum(lp) / len(lp),
            "least confident 10% of tokens": -sum(low) / len(low),
            "answer length (control)": len(lp)}


def table(title, arms, y):
    print(f"\n{title}: {sum(y)} failed, {len(y) - sum(y)} passed\n")
    print("| Signal | AUC (95% CI) | Failures caught, 70% of good kept local |\n| :--- | ---: | ---: |")
    rng, bad, ok = random.Random(c.SEED), [i for i, v in enumerate(y) if v], [i for i, v in enumerate(y) if not v]
    draws = [rng.choices(bad, k=len(bad)) + rng.choices(ok, k=len(ok)) for _ in range(d.BOOTS)]
    ys = [1] * len(bad) + [0] * len(ok)
    for n, s in arms.items():
        boot = sorted(d.auc([s[i] for i in draw], ys) for draw in draws)
        print(f"| {n} | {d.auc(s, y):.2f} ({boot[int(.025 * d.BOOTS)]:.2f} to {boot[int(.975 * d.BOOTS)]:.2f}) "
              f"| {d.caught(s, y):.0%} |")


def study(out, name, model, checkers):
    answers, grades = c.load_last(out / f"answers_{name}.jsonl"), c.load_last(out / f"grades_{name}.jsonl")
    rows = [r for r in c.bench_rows() if grades.get(r["id"], {}).get("grade") in ("PASS", "FAIL")]
    fresh = cached(out / f"conf_{name}.jsonl", rows, lambda r: generate(model, r["prompt"]))
    said = {m: cached(out / f"conf_check_{name}_{m.replace(':', '_')}.jsonl", rows,
                      lambda r, m=m: {"v": yes_no(m, CHECK.format(r["prompt"], answers[r["id"]]["text"]))})
            for m in checkers}
    for source in ("dolly", "gsm8k"):
        part = [r for r in rows if r["source"] == source]
        if not part:
            continue
        usable, y = [], []
        for r in part:
            f = fresh[r["id"]]
            grade = pre_grade(r, f["text"]) if source == "gsm8k" else None
            if f["lp"] and (grade or f["text"] == answers[r["id"]]["text"]):
                usable.append(r)
                y.append(int((grade[0] if grade else grades[r["id"]]["grade"]) == "FAIL"))
        print(f"\n{model}, {source}: {len(usable)} of {len(part)} answers usable")
        if 0 < sum(y) < len(y):
            sig = [signals(fresh[r["id"]]["lp"]) for r in usable]
            table(f"{model}, {source}, token confidence", {k: [s[k] for s in sig] for k in sig[0]}, y)
        for m, got in said.items():
            have = [r for r in part if got[r["id"]]["v"] is not None]
            table(f"{model}, {source}, answer checked by {m} ({len(have)} of {len(part)} gave YES or NO)",
                  {f"{m} says NO": [got[r["id"]]["v"] for r in have]}, [int(grades[r["id"]]["grade"] == "FAIL") for r in have])


def clock(out):
    """CPU-only timings (num_gpu 0), warm, one at a time."""
    answers = c.load_last(out / "answers_llama1b.jsonl")
    some = random.Random(c.SEED).sample([r for r in c.bench_rows() if answers.get(r["id"], {}).get("text")], 20)
    cpu = {"num_gpu": 0}
    runs = {"embed prompt (nomic-embed-text)": lambda r: d.ollama("embed", {
                "model": d.EMBED, "input": "classification: " + r["prompt"], "options": cpu}),
            "judge prompt (qwen3.5:4b)": lambda r: yes_no(d.JUDGE, d.ASK.format(r["prompt"]), **cpu),
            "check answer (llama3.2:1b)": lambda r: yes_no("llama3.2:1b", CHECK.format(r["prompt"], answers[r["id"]]["text"]), **cpu),
            "check answer (qwen3.5:4b)": lambda r: yes_no(d.JUDGE, CHECK.format(r["prompt"], answers[r["id"]]["text"]), **cpu)}
    for m in ("llama3.2:1b", d.JUDGE):
        runs[f"write {PREFIX} tokens ({m})"] = lambda r, m=m: d.ollama("chat", {
            "model": m, "stream": False, "think": False, "messages": [{"role": "user", "content": r["prompt"]}],
            "options": {"num_predict": PREFIX, "temperature": 0, "num_ctx": 4096, **cpu}})
    for name, run in runs.items():
        run(some[0])  # load and warm
        ms = []
        for r in some[1:]:
            t = time.perf_counter()
            run(r)
            ms.append((time.perf_counter() - t) * 1000)
        ms.sort()
        where = [f"{m['name']} {m['size'] / 1e9:.1f} GB, {m['size_vram'] / 1e9:.1f} on GPU" for m in ps()]
        print(f"{name}: p50 {ms[len(ms) // 2]:.0f} ms, p95 {ms[int(len(ms) * .95)]:.0f} ms | loaded: {where}", flush=True)


def ps():
    with d.urllib.request.urlopen("http://127.0.0.1:11434/api/ps", timeout=10) as r:
        return json.load(r)["models"]


if __name__ == "__main__":
    s = signals([-1.0] * PREFIX + [-3.0] * PREFIX)
    assert s[f"PRIMARY: mean logprob, first {PREFIX} tokens"] == 1 and s["mean logprob, whole answer"] == 2
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out")
    ap.add_argument("--time", action="store_true", help="time each method on the CPU instead")
    a = ap.parse_args()
    if a.time:
        clock(a.out)
    else:
        study(a.out, "llama1b", "llama3.2:1b", ["llama3.2:1b", d.JUDGE])
        study(a.out, "llama3b", "llama3.2:3b", [d.JUDGE])
