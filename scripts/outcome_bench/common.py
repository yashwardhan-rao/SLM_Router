"""Shared paths, JSONL helpers and the Wilson interval."""
import hashlib
import json
import math
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
FIXTURE = ROOT / "tests" / "fixtures" / "outcome_bench.jsonl"
LICENSE = ROOT / "tests" / "fixtures" / "outcome_bench.LICENSE.md"
SEED = 20261217
JUDGE_FREE = ("exact-match", "auto")  # grader names that are not an LLM judge


def read_jsonl(path):
    path = pathlib.Path(path)
    if not path.exists():
        return []
    # a crash mid-append can leave NUL padding, which the next append then follows on the same line
    lines = (line.replace("\x00", "").strip() for line in path.read_text("utf-8").splitlines())
    return [json.loads(line) for line in lines if line]


def write_text(path, text):
    """LF endings on every OS, so the same seed gives the same bytes."""
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def dumps(row):
    return json.dumps(row, ensure_ascii=False)


def append(path, row):
    with pathlib.Path(path).open("a", encoding="utf-8", newline="\n") as f:
        f.write(dumps(row) + "\n")


def load_last(path):
    """{id: row}, the last row per id (an error row is superseded by a later success)."""
    return {r["id"]: r for r in read_jsonl(path)}


def bench_rows():
    return read_jsonl(FIXTURE)


def sha256(path):
    return hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()


def wilson(k, n, z=1.96):
    """95% Wilson score interval (lo, hi) for k successes in n trials; k may be fractional (expected counts)."""
    if n <= 0:
        return (float("nan"), float("nan"))
    p = k / n
    den = 1 + z * z / n
    mid = (p + z * z / (2 * n)) / den
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / den
    return (max(0.0, mid - half), min(1.0, mid + half))


def pct(v):
    return "n/a" if v != v else f"{v * 100:.1f}%"


def pct_ci(k, n):
    lo, hi = wilson(k, n)
    return f"{pct(k / n if n else float('nan'))} [{pct(lo)}, {pct(hi)}]"
