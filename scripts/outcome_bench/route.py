"""route: the shipped router's decision for every prompt, cached per config in --out/routes_<config>.jsonl."""
import json
import pathlib
import subprocess
import sys
import tempfile

from . import common as c


def git_head():
    r = subprocess.run(["git", "rev-parse", "HEAD"], cwd=c.ROOT, capture_output=True, text=True)
    return r.stdout.strip() or "unknown"


def decide(config, rows):
    """Run the release binary on `rows`; returns one decision dict per row, in order."""
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=c.ROOT, check=True)
    exe = c.ROOT / "target" / "release" / ("slm-router.exe" if sys.platform == "win32" else "slm-router")
    with tempfile.TemporaryDirectory() as d:
        path = pathlib.Path(d) / "prompts.jsonl"
        c.write_text(path, "".join(c.dumps({"prompt": r["prompt"]}) + "\n" for r in rows))
        out = subprocess.run([str(exe), "route", "--config", str(config), "--prompts", str(path)],
                             cwd=c.ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    got = [json.loads(l) for l in out.splitlines() if l.strip()]
    if len(got) != len(rows) or any("error" in g for g in got):
        sys.exit("route: wrong number of decisions or a decision error: " + str([g for g in got if "error" in g][:3]))
    return got


def run(args):
    config = pathlib.Path(args.config)
    name = args.name or config.stem
    path = args.out / f"routes_{name}.jsonl"
    args.out.mkdir(parents=True, exist_ok=True)
    meta = {"config_sha256": c.sha256(config), "git_head": git_head()}
    cached = c.load_last(path)
    for r in cached.values():
        if any(r.get(k) != v for k, v in meta.items()):
            print(f"warning: {r['id']} was routed with a different config or commit; delete {path} to redo it", file=sys.stderr)
            break
    todo = [r for r in c.bench_rows() if r["id"] not in cached]
    print(f"{len(cached)} cached, {len(todo)} to route")
    if todo:
        for r, g in zip(todo, decide(config, todo)):
            c.append(path, {"id": r["id"], "target": g["target"], "reason": g["reason"], "tier": g.get("tier"),
                            "classifier_score": g.get("classifier_score"), **meta})
    return 0
