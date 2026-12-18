"""report: routers compared on outcome labels (does the chosen model's answer pass the grader?)."""
import json
import sys

import routing_bench as rb

from . import common as c


def evaluate(rows, pl):
    """Metrics for a router that keeps row i local with probability pl[i] (0 or 1, or p for random routing).

    Each row needs `lp`/`cp` (local / cloud answer passed) and `prompt`. Costs follow routing_bench.metrics:
    raw saving counts prompts sent to cloud, adjusted also charges every wrongly local prompt again at cloud price.
    """
    n = len(rows)
    fail = [not r["lp"] for r in rows]
    cost = [rb.cost(r["prompt"]) for r in rows]
    full = sum(cost)
    paid = sum((1 - p) * x for p, x in zip(pl, cost))
    redo = sum(p * x for p, x, f in zip(pl, cost, fail) if f)
    acc = sum(p * r["lp"] + (1 - p) * r["cp"] for p, r in zip(pl, rows))
    cloud = sum(r["cp"] for r in rows)
    fl = sum(p for p, f in zip(pl, fail) if f)
    return {"n": n, "local_k": sum(pl), "acc_k": acc, "n_fail": sum(fail), "fl_k": fl,
            "retained": acc / cloud if cloud else float("nan"), "saved": 1 - paid / full, "saved_adj": 1 - (paid + redo) / full}


def tune_cutoff(dev):
    """Character cutoff L (local when len(prompt) <= L) with the best chosen-answer accuracy on dev.
    Ties go to the larger L: more traffic local is cheaper at equal accuracy."""
    best = None
    for cut in [-1] + sorted({len(r["prompt"]) for r in dev}):
        acc = evaluate(dev, [float(len(r["prompt"]) <= cut) for r in dev])["acc_k"]
        if best is None or acc >= best[1]:
            best = (cut, acc)
    return best[0]


def systems(rows, dev):
    """[(name, per-row local probability)] for every router compared."""
    ours = [float(r["local"]) for r in rows]
    share = sum(ours) / len(rows)
    cut = tune_cutoff(dev)
    return [("Always local", [1.0] * len(rows)), ("Always cloud", [0.0] * len(rows)),
            (f"Random at the router's local share ({share * 100:.1f}%), expected value", [share] * len(rows)),
            (f"Length cutoff tuned on dev (local if <= {cut} chars)", [float(len(r["prompt"]) <= cut) for r in rows]),
            ("SLM_Router", ours), ("Oracle (local when the local answer passes)", [float(r["lp"]) for r in rows])]


def breakdown(rows, key):
    out = {}
    for r in rows:
        k, n = out.get(r[key], (0, 0))
        out[r[key]] = (k + (r["lp"] if r["local"] else r["cp"]), n + 1)
    return out


def join(split, local, cloud, routes, allow_partial):
    """All fixture rows with both grades and a decision, plus how many were left out and why."""
    rows, dropped = [], {"no local grade": 0, "no cloud grade": 0, "no route decision": 0}
    for r in c.bench_rows():
        miss = [m for m, d in (("no local grade", local), ("no cloud grade", cloud), ("no route decision", routes)) if r["id"] not in d]
        for m in miss[:1]:
            dropped[m] += 1
        if not miss:
            rows.append({**r, "lp": local[r["id"]]["grade"] == "PASS", "cp": cloud[r["id"]]["grade"] == "PASS",
                         "local": routes[r["id"]]["target"] == "local", "reason": routes[r["id"]]["reason"]})
    if any(dropped.values()) and not allow_partial:
        sys.exit(f"report: rows missing {dropped}; finish answer/grade/route, or pass --allow-partial to drop them")
    return rows, dropped


def render(split, rows, dev, models, judges, dropped):
    part = [r for r in rows if r["split"] == split]
    results = {name: evaluate(part, pl) for name, pl in systems(part, dev)}
    lines = [f"| Router ({split}, n={len(part)}) | Routed local | Accuracy | Quality retained vs cloud | False-local rate | "
             "Cost reduction raw / misroute-adjusted |", "| :--- | ---: | ---: | ---: | ---: | ---: |"]
    for name, m in results.items():
        fl = c.pct_ci(m["fl_k"], m["n_fail"]) if m["n_fail"] else "n/a (no local failures)"
        lines.append(f"| {name} | {c.pct_ci(m['local_k'], m['n'])} | {c.pct_ci(m['acc_k'], m['n'])} | {c.pct(m['retained'])} | "
                     f"{fl} | {c.pct(m['saved'])} / {c.pct(m['saved_adj'])} |")
    out = {"split": split, "systems": results, "models": models, "judges": judges, "excluded": dropped}
    for key in ("source", "category"):
        b = breakdown(part, key)
        out[f"router_by_{key}"] = {k: v for k, v in b.items()}
        lines.append(f"\nSLM_Router accuracy by {key}: " + "; ".join(f"{k} {c.pct_ci(*v)} (n={v[1]})" for k, v in sorted(b.items())))
    n_gsm = sum(r["source"] == "gsm8k" for r in part)
    lines += ["", f"- Accuracy: the chosen model's answer passes the grader. 95% Wilson intervals on proportions; for random routing "
              "they use expected counts. Cost columns and quality retained are ratios and have no interval.",
              f"- Models: local `{models.get('local')}`, cloud `{models.get('cloud')}`. Judge for Dolly rows: "
              f"{', '.join(judges) or 'none'} (given the prompt and the reference answer). GSM8K rows ({n_gsm}) are exact-match "
              "graded on the last number in the answer, with no LLM.",
              f"- Sample: {len(part)} {split} prompts ({len(part) - n_gsm} Dolly, {n_gsm} GSM8K); {results['Always local']['n_fail']} "
              f"local answers failed. Rows left out: {sum(dropped.values())}. The cutoff was tuned on {len(dev)} dev prompts.",
              f"- Cost: gpt-6.2-sol ${rb.PRICE[1]:.2f} / ${rb.PRICE[2]:.2f} per 1M tokens, {rb.OUT_TOKENS} output tokens assumed per request, "
              "input tokens estimated by the router; a counterfactual, not a bill."]
    return "\n".join(lines), out


def run(args):
    tables = {n: c.load_last(args.out / f"{kind}_{n}.jsonl") for kind, n in (("grades", args.local), ("grades", args.cloud))}
    routes = c.load_last(args.out / f"routes_{args.route}.jsonl")
    rows, dropped = join(args.split, tables[args.local], tables[args.cloud], routes, args.allow_partial)
    dev = [r for r in rows if r["split"] == "dev"]
    models = {k: next((r.get("model") for r in c.read_jsonl(args.out / f"answers_{n}.jsonl")), "?")
              for k, n in (("local", args.local), ("cloud", args.cloud))}
    judges = sorted({g["judge"] for t in tables.values() for g in t.values()} - set(c.JUDGE_FREE))
    md, out = render(args.split, rows, dev, models, judges, dropped)
    c.write_text(args.out / f"report_{args.split}.md", md + "\n")
    c.write_text(args.out / f"report_{args.split}.json", json.dumps(out, indent=1))
    print(md)
    return 0
