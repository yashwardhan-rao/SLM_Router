"""labels (calibrate input), audit (a sample for a human to re-grade) and kappa (human vs judge agreement)."""
import json
import random
import sys

from . import common as c


def labels(args):
    grades = c.load_last(args.out / f"grades_{args.local}.jsonl")
    rows = [r for r in c.bench_rows() if r["split"] == "dev"]
    missing = [r["id"] for r in rows if r["id"] not in grades]
    if missing:
        sys.exit(f"labels: {len(missing)} dev prompts have no grade for {args.local}; run grade first")
    path = args.out / f"labels_{args.local}.jsonl"
    c.write_text(path, "".join(c.dumps({"prompt": r["prompt"], "label": "local" if grades[r["id"]]["grade"] == "PASS" else "cloud"})
                               + "\n" for r in rows))
    n_local = sum(grades[r["id"]]["grade"] == "PASS" for r in rows)
    print(f"{path}: {len(rows)} dev rows, {n_local} local, {len(rows) - n_local} cloud\n"
          f"next: slm-router calibrate --labels {path}")
    return 0


def audit(args):
    answers = c.load_last(args.out / f"answers_{args.name}.jsonl")
    grades = c.load_last(args.out / f"grades_{args.name}.jsonl")
    pool = [r for r in c.bench_rows() if r["source"] == "dolly" and r["id"] in grades
            and grades[r["id"]]["judge"] not in c.JUDGE_FREE]
    pick = random.Random(c.SEED).sample(pool, min(args.n, len(pool)))
    out = [{"id": r["id"], "prompt": r["prompt"], "reference": r["reference"], "answer": answers[r["id"]]["text"],
            "verdict": grades[r["id"]]["grade"]} for r in pick]
    path = args.out / f"audit_{args.name}.json"
    c.write_text(path, json.dumps(out, indent=1, ensure_ascii=False))
    print(f"{path}: {len(out)} rows. Re-grade each as PASS or FAIL in a JSON object {{id: verdict}}, then run kappa.")
    return 0


def cohen(pairs):
    """(agreement, kappa) for [(a, b)] verdict pairs; kappa is nan when chance agreement is 1."""
    n = len(pairs)
    agree = sum(a == b for a, b in pairs) / n
    pe = sum((sum(a == v for a, _ in pairs) / n) * (sum(b == v for _, b in pairs) / n) for v in ("PASS", "FAIL"))
    return agree, (agree - pe) / (1 - pe) if pe < 1 else float("nan")


def kappa(args):
    human = json.loads(open(args.human, encoding="utf-8").read())
    grades = c.load_last(args.out / f"grades_{args.name}.jsonl")
    pairs = [(str(v).upper(), grades[i]["grade"]) for i, v in human.items() if i in grades]
    bad = [p for p in pairs if p[0] not in ("PASS", "FAIL")]
    if not pairs or bad:
        sys.exit(f"kappa: {len(pairs)} usable verdicts, {len(bad)} not PASS or FAIL")
    agree, k = cohen(pairs)
    print(f"{len(pairs)} human verdicts vs judge: agreement {agree * 100:.1f}%, Cohen's kappa {k:.3f}")
    return 0
