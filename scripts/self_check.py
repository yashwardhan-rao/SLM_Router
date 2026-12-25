#!/usr/bin/env python3
"""Experiment: can qwen3.5:4b, thinking off, catch its OWN wrong answers, or does it need a different checker?

    uv run --with pyarrow python scripts/self_check.py SPROUT_DIR --out OUTCOME_OUT

answer_confidence.py found that qwen3.5:4b catches llama3.2:1b's mistakes, but there a stronger model checks a weaker
one. Fixed before the first run: 200 random MMLU-Pro questions (from SPROUT's test split; exam questions with a known
letter) decide, GSM8K's 100 are secondary, both graded without an LLM. Primary: qwen3.5:4b says NO to its own answer.
Secondary: phi4-mini as a similar-sized checker, and token confidence. Same pass mark: AUC >= 0.65, 95% CI above 0.50.
An answer with no final letter counts as wrong. Offline; the router does not use this.
"""
import argparse
import json
import pathlib
import random
import re

import pyarrow.parquet as pq

import answer_confidence as ac
import difficulty_spike as d
import judge
from outcome_bench import common as c
from outcome_bench.grade import gsm_pass

MODEL, OTHER = "qwen3.5:4b", "phi4-mini:latest"
LETTER = re.compile(r"answer is[\s:*$`]*(?:\\boxed\{|\\text\{)*\(?([A-J])\b", re.I)


def letter(text):
    found = LETTER.findall(text)
    return found[-1].upper() if found else None


def generate(prompt):
    body = {"model": MODEL, "messages": [{"role": "user", "content": prompt}], "max_tokens": 1500, "temperature": 0,
            "reasoning_effort": "none", "logprobs": True}
    req = d.urllib.request.Request(judge.OLLAMA + "/chat/completions", json.dumps(body).encode(),
                                   {"content-type": "application/json"})
    with d.urllib.request.urlopen(req, timeout=300) as r:
        got = json.load(r)["choices"][0]
    return {"text": got["message"].get("content") or "", "cut": got["finish_reason"] == "length",
            "lp": [round(t["logprob"], 4) for t in (got.get("logprobs") or {}).get("content") or []]}


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("sprout", type=pathlib.Path)
    ap.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out")
    a = ap.parse_args()
    t = pq.read_table(a.sprout / "test-0000.parquet", columns=["key", "dataset", "prompt", "golden_answer"]).to_pylist()
    mmlu = sorted((r for r in t if r["dataset"] == "TIGER-Lab/MMLU-Pro"), key=lambda r: r["key"])
    sets = {"MMLU-Pro": [{"id": r["key"], "prompt": r["prompt"], "ok": lambda s, g=r["golden_answer"][0]: letter(s) == g}
                         for r in random.Random(c.SEED).sample(mmlu, 200)],
            "GSM8K": [{**r, "ok": lambda s, g=r["reference"]: gsm_pass(s, g)} for r in c.bench_rows() if r["source"] == "gsm8k"]}
    for name, rows in sets.items():
        got = ac.cached(a.out / "conf_qwen4b.jsonl", rows, lambda r: generate(r["prompt"]))
        y = [int(not r["ok"](got[r["id"]]["text"])) for r in rows]
        print(f"\n{name}: {sum(got[r['id']]['cut'] for r in rows)} answers cut off at 1,500 tokens")
        arms = {}
        for m in (MODEL, OTHER):
            say = ac.cached(a.out / f"conf_check_qwen4b_{m.replace(':', '_')}.jsonl", rows,
                            lambda r, m=m: {"v": ac.yes_no(m, ac.CHECK.format(r["prompt"], got[r["id"]]["text"]))})
            silent = sum(say[r["id"]]["v"] is None for r in rows)
            arms[("PRIMARY: " if m == MODEL else "") + f"{m} says NO ({silent} gave neither, scored 0.5)"] = [
                .5 if say[r["id"]]["v"] is None else say[r["id"]]["v"] for r in rows]
        sig = [ac.signals(got[r["id"]]["lp"]) for r in rows]
        arms.update({k.replace("PRIMARY: ", ""): [s[k] for s in sig] for k in sig[0]})
        ac.table(f"{MODEL}'s own answers, {name}", arms, y)


if __name__ == "__main__":
    assert letter("The answer is **(C)**.") == "C" and letter("so The answer is $\\boxed{D}$") == "D" and letter("A cat") is None
    main()
