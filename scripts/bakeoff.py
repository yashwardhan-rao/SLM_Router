#!/usr/bin/env python3
"""Local model bake-off: which Ollama model should be the local tier on this machine?

Each model answers every prompt in tests/fixtures/routing_eval.json; a cloud judge grades each answer
PASS or FAIL with judge.py's rubric. Reports pass rate on the easy prompts (what the router keeps
local) and the hard ones (what a stronger local model might also take), answer latency, and decode
speed on the GPU and with the GPU disabled (a rough stand-in for a laptop without one).

    JUDGE_API_KEY=$GROQ_API_KEY python scripts/bakeoff.py --out bakeoff \\
        --models llama3.2:1b llama3.2:3b phi4-mini \\
        --judge-base https://api.groq.com/openai/v1 --judge-model openai/gpt-oss-120b

Answers and grades are cached in --out, so a run stopped by a rate limit resumes where it stopped.
Standard library only.
"""
import argparse
import json
import pathlib
import statistics
import sys
import time
import urllib.error
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import judge  # noqa: E402  (ask, grade_batch, chunks, add_args, PACE)

NATIVE = "http://127.0.0.1:11434/api"
PROBE = "Explain in one paragraph how a hash map handles collisions."


def chat(model, prompt, max_tokens, options=None):
    """One native Ollama chat. Returns (answer text, seconds, decode tokens/s, hit the token cap)."""
    body = {"model": model, "stream": False, "messages": [{"role": "user", "content": prompt}],
            "options": {"num_predict": max_tokens, "temperature": 0, **(options or {})}}
    req = urllib.request.Request(NATIVE + "/chat", json.dumps(body).encode(), {"content-type": "application/json"})
    for attempt in range(3):
        start = time.perf_counter()
        try:
            with urllib.request.urlopen(req, timeout=900) as resp:
                r = json.load(resp)
            break
        except urllib.error.HTTPError as e:
            msg = e.read()
            if e.code == 500 and b"repeat limit" in msg:  # Ollama aborted a looping answer: a failed answer
                return judge.LOOPED, time.perf_counter() - start, 0.0, False
            if e.code != 500 or attempt == 2:
                raise
            time.sleep(5)  # a transient 500, seen while Ollama was also pulling models
    took = time.perf_counter() - start
    tps = r.get("eval_count", 0) / max(r.get("eval_duration", 1) / 1e9, 1e-9)
    # Thinking models put their reasoning in `thinking`; the router's client sees only `content`.
    return r["message"].get("content", ""), took, tps, r.get("done_reason") == "length"


def jsonl(path):
    return [json.loads(l) for l in path.read_text("utf-8").splitlines() if l.strip()] if path.exists() else []


def answers(args, model, cases, path):
    done = {r["id"] for r in jsonl(path)}
    with path.open("a", encoding="utf-8") as f:
        for c in cases:
            if c["id"] in done:
                continue
            text, took, tps, cut = chat(model, c["prompt"], args.answer_tokens)
            f.write(json.dumps({"id": c["id"], "text": text, "secs": took, "tps": tps, "cut": cut}) + "\n")
            f.flush()
            print(f"{model:14} {c['id']:4} {took:6.1f}s {tps:5.0f} tok/s{' CUT' if cut else ''}", flush=True)
    return {r["id"]: r for r in jsonl(path)}


def grades(args, cases, got, path):
    done = {r["id"]: r["grade"] for r in jsonl(path)}
    todo = [c for c in cases if c["id"] not in done]
    with path.open("a", encoding="utf-8") as f:
        for part in judge.chunks(todo, args.judge_batch):
            # An empty answer (thinking ran out of tokens) gets a placeholder the judge fails.
            pairs = [(c["prompt"], got[c["id"]]["text"] or "[no answer]") for c in part]
            v = judge.split_retry(lambda p: judge.grade_batch(args, p), pairs)  # halves a batch the judge finds too long
            for i, c in enumerate(part):
                if i in v:  # ungraded items are retried on the next run
                    done[c["id"]] = "PASS" if v[i] == "local" else "FAIL"
                    f.write(json.dumps({"id": c["id"], "grade": done[c["id"]]}) + "\n")
            f.flush()
    return done


def cpu_tps(model):
    chat(model, PROBE, 8, {"num_gpu": 0})  # load the CPU copy first, so the timing is decode only
    runs = [chat(model, PROBE, 128, {"num_gpu": 0}) for _ in range(2)]
    unload(model)
    return speed((text, tps) for text, _, tps, _ in runs)


def speed(runs):
    """Median decode tokens/s of (text, tps) runs. A looped answer was aborted, so it has no speed."""
    tps = [t for text, t in runs if text != judge.LOOPED]
    return statistics.median(tps) if tps else None


def unload(model):
    """Free the model's RAM now instead of after Ollama's keep-alive, so models never pile up."""
    body = json.dumps({"model": model, "keep_alive": 0}).encode()
    urllib.request.urlopen(urllib.request.Request(NATIVE + "/generate", body, {"content-type": "application/json"}))


def summarize(model, cases, got, g, cpu):
    def rate(kind):
        ids = [c["id"] for c in cases if c["expect"] == kind and c["id"] in g]
        return sum(g[i] == "PASS" for i in ids), len(ids)
    secs = sorted(r["secs"] for r in got.values())
    return {"model": model, "easy": rate("local"), "hard": rate("cloud"),
            "p50_s": statistics.median(secs), "p95_s": secs[int(0.95 * (len(secs) - 1))],
            "gpu_tps": speed((r["text"], r["tps"]) for r in got.values()), "cpu_tps": cpu,
            "cut": sum(r["cut"] for r in got.values())}


def table(rows):
    print("\n| Model | Easy passed | Hard passed | Answer p50 / p95 | Decode GPU / CPU-only | Hit token cap |")
    print("| :--- | ---: | ---: | ---: | ---: | ---: |")
    for r in rows:
        (ep, en), (hp, hn) = r["easy"], r["hard"]
        gpu, cpu = ("n/a" if x is None else f"{x:.0f}" for x in (r["gpu_tps"], r["cpu_tps"]))
        print(f"| `{r['model']}` | {ep}/{en} ({ep / max(en, 1):.0%}) | {hp}/{hn} ({hp / max(hn, 1):.0%}) | "
              f"{r['p50_s']:.1f} / {r['p95_s']:.1f} s | {gpu} / {cpu} tok/s | {r['cut']} |")


def self_check():
    got = {"a": {"text": "x", "secs": 1.0, "tps": 10, "cut": False},
           "b": {"text": "y", "secs": 3.0, "tps": 30, "cut": True},
           "c": {"text": judge.LOOPED, "secs": 2.0, "tps": 0.0, "cut": False}}
    cases = [{"id": "a", "expect": "local"}, {"id": "b", "expect": "cloud"}]
    s = summarize("m", cases, got, {"a": "PASS", "b": "FAIL"}, 5.0)
    assert (s["easy"], s["hard"], s["p50_s"], s["cut"], s["gpu_tps"]) == ((1, 1), (0, 1), 2.0, 1, 20), s
    assert speed([(judge.LOOPED, 0.0), (judge.LOOPED, 0.0)]) is None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    judge.add_args(ap)
    ap.add_argument("--models", nargs="+", required=True)
    ap.add_argument("--out", required=True, help="directory for cached answers, grades and results.json")
    ap.set_defaults(answer_tokens=1024)
    args = ap.parse_args()
    judge.PACE[0] = args.pace
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    cases = json.loads((judge.ROOT / "tests" / "fixtures" / "routing_eval.json").read_text("utf-8"))
    rows = []
    for m in args.models:
        tag = m.replace(":", "_").replace("/", "_")
        got = answers(args, m, cases, out / f"{tag}.answers.jsonl")
        g = grades(args, cases, got, out / f"{tag}.grades.jsonl")
        rows.append(summarize(m, cases, got, g, cpu_tps(m)))
        (out / "results.json").write_text(json.dumps(rows, indent=1), "utf-8")
    table(rows)


if __name__ == "__main__":
    self_check()
    main()
