#!/usr/bin/env python3
"""Follow-up to self_check.py: ask for the self-check as the next turn of the same chat, so the prompt cache is reused.

    python scripts/followup_check.py --out OUTCOME_OUT --sprout SPROUT_DIR   # accuracy (GPU is fine)
    python scripts/followup_check.py --out OUTCOME_OUT --time                # added time, 4 CPU threads, no GPU

Added after self_check.py's results were seen, so its accuracy is exploratory. Same answers, grades and pass mark.
"""
import argparse
import math
import pathlib
import time

import answer_confidence as ac
import difficulty_spike as d
from outcome_bench import common as c
from self_check import MODEL, letter
from outcome_bench.grade import gsm_pass

NEXT = "Is your answer above correct and complete? Reply with one word, YES or NO."
CPU = {"num_gpu": 0, "num_thread": 4, "num_ctx": 4096, "temperature": 0}


def ask(messages, **options):
    return d.ollama("chat", {"model": MODEL, "stream": False, "think": False, "logprobs": True, "top_logprobs": 20,
                             "keep_alive": "10m", "messages": messages,
                             "options": {"num_predict": 1, "temperature": 0, "num_ctx": 4096, **options}})


def says_no(reply):
    p = {"YES": 0.0, "NO": 0.0}
    for t in reply["logprobs"][0]["top_logprobs"]:
        word = t["token"].strip().upper()
        if word in p:
            p[word] += math.exp(t["logprob"])
    return p["NO"] / sum(p.values()) if sum(p.values()) else .5


def turns(prompt, answer):
    return [{"role": "user", "content": prompt}, {"role": "assistant", "content": answer}, {"role": "user", "content": NEXT}]


def accuracy(out, sprout):
    import pyarrow.parquet as pq
    t = pq.read_table(sprout / "test-0000.parquet", columns=["key", "prompt", "golden_answer"]).to_pylist()
    exam = {r["key"]: r for r in t}
    maths = {r["id"]: r for r in c.bench_rows() if r["source"] == "gsm8k"}
    got = c.load_last(out / "conf_qwen4b.jsonl")
    rows = [{"id": i, "prompt": (maths.get(i) or exam[i])["prompt"]} for i in got]
    say = ac.cached(out / "conf_followup_qwen4b.jsonl", rows,
                    lambda r: {"v": says_no(ask(turns(r["prompt"], got[r["id"]]["text"])))})
    wrong = {i: int(not (gsm_pass(g["text"], maths[i]["reference"]) if i in maths
                         else letter(g["text"]) == exam[i]["golden_answer"][0])) for i, g in got.items()}
    for name, ids in (("MMLU-Pro", [i for i in got if i not in maths]),
                      ("MMLU-Pro, uncut answers", [i for i in got if i not in maths and not got[i]["cut"]]),
                      ("GSM8K", [i for i in got if i in maths])):
        ac.table(name, {"follow-up self-check": [say[i]["v"] for i in ids]}, [wrong[i] for i in ids])


def clock(n=5, tokens=150):
    rows = [r for r in c.bench_rows() if r["source"] == "dolly"][:n]
    ask([{"role": "user", "content": "hi"}], **CPU)  # load
    print("| prompt tokens | write answer | follow-up check | separate check | judge the prompt first |\n|---:|---:|---:|---:|---:|")
    ms = lambda f: (time.perf_counter(), f(), time.perf_counter())
    for r in rows:
        t0, a, t1 = ms(lambda: ask([{"role": "user", "content": r["prompt"]}], **{**CPU, "num_predict": tokens}))
        t2, _, t3 = ms(lambda: ask(turns(r["prompt"], a["message"]["content"]), **CPU))
        t4, _, t5 = ms(lambda: ask([{"role": "user", "content": ac.CHECK.format(r["prompt"], a["message"]["content"])}], **CPU))
        t6, _, t7 = ms(lambda: ask([{"role": "user", "content": d.ASK.format(r["prompt"])}], **CPU))
        print(f"| {a['prompt_eval_count']} | {t1 - t0:.1f} s ({a['eval_count']} tok) | {t3 - t2:.2f} s | {t5 - t4:.2f} s | {t7 - t6:.2f} s |", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out")
    ap.add_argument("--sprout", type=pathlib.Path)
    ap.add_argument("--time", action="store_true")
    a = ap.parse_args()
    clock() if a.time else accuracy(a.out, a.sprout)
