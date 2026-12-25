#!/usr/bin/env python3
"""Step 0 of the answer check: can qwen3.5:4b spot its own wrong answers on EVERYDAY prompts (Dolly)?

    uv run --with pyarrow python scripts/everyday_check.py answer --out OUTCOME_OUT
    JUDGE_API_KEY=... uv run --with pyarrow python scripts/everyday_check.py grade --judge gpt-oss --out OUTCOME_OUT
    uv run --with pyarrow python scripts/everyday_check.py report --out OUTCOME_OUT

Fixed before the first run: 200 Dolly prompts drawn with c.SEED (the judge's free quota caps the number).
- Labels: gpt-oss-120b, which sees the human reference answer and is not related to the checker. qwen3.8-27b grades the
  same answers to show how noisy the labels are; it shares a family with the checker, so it never decides.
- Primary: qwen3.5:4b says NO to its own answer. Pass mark as before: AUC >= 0.65 with its 95% CI above 0.50.
- Secondary: token confidence, length, and both judges' agreed rows. Cut-offs 0.2, 0.5 and 0.8 were chosen earlier.
`answer` and `grade` resume, and can run at the same time. Offline; the router does not use this.
"""
import argparse
import os
import pathlib
import random
import time
import types

import answer_confidence as ac
import judge
from outcome_bench import common as c, grade
from self_check import MODEL, generate

N, BATCH = 200, 5
JUDGES = {"gpt-oss": ("openai/gpt-oss-120b", "low"), "qwen": ("qwen/qwen3.8-27b", "none")}


def sample():
    rows = sorted((r for r in c.bench_rows() if r["source"] == "dolly"), key=lambda r: r["id"])
    return random.Random(c.SEED).sample(rows, N)


def grades_path(out, name):
    return out / f"grades_qwen4b_dolly.{name}.jsonl"


def answer(a, rows):
    got = ac.cached(a.out / "conf_qwen4b_dolly.jsonl", rows, lambda r: generate(r["prompt"]))
    ac.cached(a.out / "conf_check_qwen4b_dolly.jsonl", rows,
              lambda r: {"v": ac.yes_no(MODEL, ac.CHECK.format(r["prompt"], got[r["id"]]["text"]))})


def grade_all(a, rows):
    """Grade in sample order as answers arrive, so stopping early still leaves a random subset."""
    model, effort = JUDGES[a.judge]
    judge.PACE[0] = a.pace
    args = types.SimpleNamespace(judge_base="https://api.groq.com/openai/v1", judge_model=model, judge_tokens=1500,
                                 judge_key=os.environ["JUDGE_API_KEY"], judge_effort=effort, judge_batch=BATCH)
    path = grades_path(a.out, a.judge)
    skipped = set()
    while True:
        done, answers = c.load_last(path), c.load_last(a.out / "conf_qwen4b_dolly.jsonl")
        left = [r for r in rows if r["id"] not in done and r["id"] not in skipped]
        ready = [r for r in left if r["id"] in answers][:BATCH]
        if not left:
            print(f"{len(done)} graded, {len(skipped)} skipped")
            return
        if len(ready) < min(BATCH, len(left)):
            time.sleep(5)
            continue
        after = grade.grade_set(args, ready, answers, path, lambda part: grade.judge_call(args, part))
        skipped |= {r["id"] for r in ready if r["id"] not in after}


def cutoffs(no, y):
    print("\n| Cut-off | Sent to the cloud | Wrong answers caught | Right answers sent up | Wrong among answers kept local |")
    print("| ---: | ---: | ---: | ---: | ---: |")
    for cut in (2, 0.2, 0.5, 0.8):
        up = [v >= cut for v in no]
        bad, kept = sum(u and w for u, w in zip(up, y)), len(y) - sum(up)
        print(f"| {'none' if cut > 1 else cut} | {sum(up)} of {len(y)} | {bad} of {sum(y)} | {sum(up) - bad} of "
              f"{len(y) - sum(y)} | {c.pct_ci(sum(y) - bad, kept)} |")


def report(a, rows):
    got, say = c.load_last(a.out / "conf_qwen4b_dolly.jsonl"), c.load_last(a.out / "conf_check_qwen4b_dolly.jsonl")
    g = {j: {i: r["grade"] == "FAIL" for i, r in c.load_last(grades_path(a.out, j)).items()} for j in JUDGES}
    main, second = g["gpt-oss"], g["qwen"]

    def show(title, ids, label):
        y = [int(label[i]) for i in ids]
        if not 0 < sum(y) < len(y):
            return print(f"\n{title}: {sum(y)} of {len(y)} wrong, nothing to rank")
        no = [.5 if say[i]["v"] is None else say[i]["v"] for i in ids]
        sig = [ac.signals(got[i]["lp"] or [0.0]) for i in ids]
        ac.table(title, {"PRIMARY: self-check says NO": no,
                         **{k.replace("PRIMARY: ", ""): [s[k] for s in sig] for k in sig[0]}}, y)
        cutoffs(no, y)
    ids = [r["id"] for r in rows if r["id"] in main and r["id"] in say]
    print(f"{len(ids)} of {N} graded; {sum(got[i]['cut'] for i in ids)} answers cut off; "
          f"{sum(say[i]['v'] is None for i in ids)} checks gave neither YES nor NO")
    show("gpt-oss-120b's grades (decides)", ids, main)
    show("gpt-oss-120b's grades, uncut answers", [i for i in ids if not got[i]["cut"]], main)
    both = [i for i in ids if i in second]
    if both:
        n = len(both)
        same = sum(main[i] == second[i] for i in both) / n
        p, q = sum(main[i] for i in both) / n, sum(second[i] for i in both) / n
        chance = p * q + (1 - p) * (1 - q)
        print(f"\nJudges agree on {same:.0%} of {n} answers, kappa {(same - chance) / (1 - chance):.2f}")
        show("rows where both judges agree", [i for i in both if main[i] == second[i]], main)
        show("qwen3.8-27b's grades", both, second)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("stage", choices=("answer", "grade", "report"))
    ap.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out")
    ap.add_argument("--judge", choices=JUDGES, default="gpt-oss")
    ap.add_argument("--pace", type=float, default=38, help="seconds between judge calls (8,000 tokens a minute)")
    a = ap.parse_args()
    {"answer": answer, "grade": grade_all, "report": report}[a.stage](a, sample())
