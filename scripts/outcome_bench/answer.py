"""answer: one model answers every fixture prompt; cached by id in --out/answers_<name>.jsonl, resumable."""
import os
import sys
import urllib.error

import judge

from . import common as c


def one(args, prompt):
    """(row fields for one answer). A looped answer is a failed answer; an empty one too; other errors are retried."""
    info = {}
    try:
        text = judge.ask(args.base, args.model, prompt, args.max_tokens, key=args.key, cut_ok=True, effort=args.effort,
                         cloud=args.cloud, info=info, temperature=0)
    except urllib.error.HTTPError as e:
        if e.code == 500 and b"repeat limit" in e.read():
            return {"text": judge.LOOPED}
        return {"error": f"HTTP {e.code}"}
    except RuntimeError:  # empty reply: deterministic at temperature 0, so record it as a failed answer
        return {"text": "", "ms": info.get("ms"), "tokens": info.get("tokens")}
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        return {"error": str(e)[:200]}
    return {"text": text, "ms": round(info["ms"], 1), "tokens": info.get("tokens"), "cut": info.get("finish") == "length"}


def run(args):
    judge.PACE[0] = args.pace
    path = args.out / f"answers_{args.name}.jsonl"
    args.out.mkdir(parents=True, exist_ok=True)
    done = {i for i, r in c.load_last(path).items() if "error" not in r}
    todo = [r for r in c.bench_rows() if r["id"] not in done]
    print(f"{len(done)} cached, {len(todo)} to answer", flush=True)
    errors = 0
    for i, r in enumerate(todo, 1):
        got = one(args, r["prompt"])
        c.append(path, {"id": r["id"], "model": args.model, **got})
        errors += "error" in got
        if "error" in got:
            print(f"{r['id']}: {got['error']} (retried next run)", file=sys.stderr, flush=True)
        elif i % 25 == 0:
            print(f"{i}/{len(todo)}", flush=True)
    print(f"done, {errors} errors; rerun to retry them" if errors else "done")
    return 1 if errors else 0


def add_args(ap):
    ap.add_argument("--name", required=True, help="label for this answer set, e.g. local or cloud")
    ap.add_argument("--base", required=True, help="OpenAI-compatible base URL ending in /v1")
    ap.add_argument("--model", required=True)
    ap.add_argument("--key", default=os.environ.get("ANSWER_API_KEY"), help="default: $ANSWER_API_KEY")
    ap.add_argument("--max-tokens", type=int, default=768)
    ap.add_argument("--cloud", action="store_true", help="paid API: pace calls (--pace) and send --effort and the key")
    ap.add_argument("--effort", default=None, help="reasoning_effort, sent only with --cloud (default: not sent)")
    ap.add_argument("--pace", type=float, default=judge.PACE[0], help="seconds between --cloud calls")
