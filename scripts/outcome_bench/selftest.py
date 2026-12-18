"""Offline checks with fake answers, fake judges and tiny hand-computed examples. No network, no Ollama."""
import io
import pathlib
import tempfile
import urllib.error
from types import SimpleNamespace

import judge
import routing_bench as rb

from . import answer, audit, build, common as c, grade, report


def numbers():
    for text, want in [("$1,234.00", 1234.0), ("the answer is 18.", 18.0), ("so -5 degrees", -5.0), ("x = 3-2", 2.0),
                       ("3.50 then 7.0", 7.0), ("It costs -$12.", -12.0), ("no digits here", None), ("", None),
                       ("a1 then 4", 4.0), ("**42**", 42.0)]:
        assert grade.last_number(text) == want, (text, grade.last_number(text), want)
    assert grade.gsm_pass("so $1,000.", "1000") and not grade.gsm_pass("1001", "1000") and not grade.gsm_pass("none", "3")
    lo, hi = c.wilson(1, 2)  # hand value: centre 0.5, half-width 0.4055
    assert abs(lo - 0.0945) < 1e-3 and abs(hi - 0.9055) < 1e-3, (lo, hi)
    assert c.wilson(0, 0)[0] != c.wilson(0, 0)[0] and c.wilson(0, 10)[0] == 0.0


def tiny():
    prompts = ["a" * 5, "b" * 10, "c" * 20, "d" * 40]
    flags = [(True, True, True), (True, True, False), (False, True, True), (False, False, False)]  # lp, cp, router local
    return [{"prompt": p, "lp": lp, "cp": cp, "local": loc} for p, (lp, cp, loc) in zip(prompts, flags)]


def report_math():
    rows = tiny()
    us = report.evaluate(rows, [float(r["local"]) for r in rows])
    # router: row0 local+pass, row1 cloud+pass, row2 local but local failed, row3 cloud but cloud failed -> 2/4
    assert (us["acc_k"], us["n_fail"], us["fl_k"], us["local_k"]) == (2, 2, 1, 2), us
    assert abs(us["retained"] - 2 / 3) < 1e-9
    cost = [rb.cost(r["prompt"]) for r in rows]
    assert abs(us["saved"] - (cost[1] + 0 + 0 + 0 + 0) * 0 - (1 - (cost[1] + cost[3]) / sum(cost))) < 1e-9
    assert abs(us["saved_adj"] - (1 - (cost[1] + cost[3] + cost[2]) / sum(cost))) < 1e-9
    # routing_bench.metrics agrees when labels are "local iff the local answer passed"
    labelled = [{"prompt": r["prompt"], "label": "local" if r["lp"] else "cloud"} for r in rows]
    m = rb.metrics(labelled, [r["local"] for r in rows])
    assert abs(m["saved"] - us["saved"]) < 1e-9 and abs(m["saved_adj"] - us["saved_adj"]) < 1e-9
    fl_k, fl_n = m["false_local"]  # (count, total), as the Wilson-interval columns need
    assert (fl_k, fl_n) == (us["fl_k"], us["n_fail"])
    rnd = report.evaluate(rows, [0.5] * 4)  # expected value: 0.5 * 2 local passes + 0.5 * 3 cloud passes
    assert rnd["acc_k"] == 2.5 and abs(rnd["saved"] - 0.5) < 1e-9 and rnd["fl_k"] == 1.0
    orc = report.evaluate(rows, [float(r["lp"]) for r in rows])
    assert orc["acc_k"] == 3 and orc["fl_k"] == 0
    assert report.evaluate(rows, [0.0] * 4)["acc_k"] == 3 and report.evaluate(rows, [1.0] * 4)["fl_k"] == 2
    dev = [{"prompt": "x" * n, "lp": n <= 10, "cp": True} for n in (5, 10, 20, 40)]
    assert report.tune_cutoff(dev) == 10  # accuracy ties at -1, 5 and 10; the larger cutoff wins
    assert report.breakdown([{"k": "a", "local": True, "lp": True, "cp": False}] * 2, "k") == {"a": (2, 2)}


def judge_paths(tmp):
    rows = [{"id": f"d{i}", "source": "dolly", "prompt": "q", "reference": "r"} for i in range(5)]
    rows.append({"id": "g", "source": "gsm8k", "prompt": "q", "reference": "18"})
    rows.append({"id": "e", "source": "dolly", "prompt": "q", "reference": "r"})
    answers = {r["id"]: {"id": r["id"], "text": "18" if r["id"] == "g" else "an answer"} for r in rows}
    answers["e"]["text"] = judge.LOOPED
    calls = []

    def fake(part):  # rejects batches over 2 as too long, like a 413 from the judge
        calls.append(len(part))
        if len(part) > 2:
            raise urllib.error.HTTPError("u", 413, "big", {}, io.BytesIO(b""))
        return {i: "PASS" for i in range(len(part))}
    args = SimpleNamespace(judge_batch=5, judge_model="fake-judge")
    path = tmp / "grades.jsonl"
    got = grade.grade_set(args, rows, answers, path, fake)
    assert len(got) == 7 and got["g"]["judge"] == "exact-match" and got["e"]["grade"] == "FAIL" and got["d4"]["judge"] == "fake-judge"
    assert all(got[f"d{i}"]["grade"] == "PASS" for i in range(5)) and calls == [5, 2, 3, 1, 2], calls  # 5 -> 2 + 3 -> 1 + 2
    calls.clear()
    grade.grade_set(args, rows, answers, path, fake)
    assert calls == [] and len(c.read_jsonl(path)) == 7, "a rerun must not regrade cached ids"


def answers_resume(tmp):
    rows = [{"id": f"p{i}", "prompt": f"q{i}"} for i in range(3)]
    seen = []

    def fake_ask(base, model, prompt, max_tokens, **kw):
        seen.append(prompt)
        if prompt == "q1" and seen.count("q1") == 1:
            raise urllib.error.HTTPError("u", 500, "x", {}, io.BytesIO(b"boom"))
        if prompt == "q2":
            raise urllib.error.HTTPError("u", 500, "x", {}, io.BytesIO(b"repeat limit"))
        kw["info"].update(ms=12.3456, tokens=7, finish="stop")
        return "ans " + prompt
    real_ask, real_rows = judge.ask, c.bench_rows
    judge.ask, c.bench_rows = fake_ask, lambda: rows
    try:
        args = SimpleNamespace(name="t", base="b", model="m", key=None, max_tokens=8, cloud=False, effort=None, pace=0, out=tmp)
        assert answer.run(args) == 1  # q1 errored
        assert answer.run(args) == 0 and seen == ["q0", "q1", "q2", "q1"], seen  # only the error is retried
        assert answer.run(args) == 0 and len(seen) == 4
    finally:
        judge.ask, c.bench_rows = real_ask, real_rows
    got = c.load_last(tmp / "answers_t.jsonl")
    assert got["p1"]["text"] == "ans q1" and got["p0"]["tokens"] == 7 and got["p2"]["text"] == judge.LOOPED
    torn = tmp / "torn.jsonl"  # what a crash mid-append left in a real cache
    torn.write_bytes(b'{"id": "a"}\n' + b"\x00" * 9)
    c.append(torn, {"id": "b"})
    assert [r["id"] for r in c.read_jsonl(torn)] == ["a", "b"]


def building_and_kappa():
    mk = lambda i, cat: {"id": f"dolly-{i}", "source": "dolly", "category": cat, "prompt": " ".join(f"{cat}{i}w{j}" for j in range(8)), "reference": "r"}
    cands = {"a": [mk(i, "a") for i in range(10)], "gsm8k": [{**mk(i, "g"), "id": f"gsm8k-{i}", "source": "gsm8k", "category": "gsm8k"} for i in range(10)]}
    bad = rb.bigrams(cands["a"][0]["prompt"])  # a forbidden prompt identical to one candidate
    one, worst = build.sample(cands, [bad], 1, per_dolly=5, n_gsm=5)
    assert one == build.sample(cands, [bad], 1, per_dolly=5, n_gsm=5)[0] and worst < 0.5
    assert "dolly-0" not in {r["id"] for r in one} and len(one) == 10
    assert sorted(sum(r["split"] == "dev" for r in one if r["category"] == k) for k in ("a", "gsm8k")) == [2, 2]
    assert audit.cohen([("PASS", "PASS"), ("PASS", "FAIL"), ("FAIL", "FAIL"), ("FAIL", "FAIL")]) == (0.75, 0.5)


def run():
    numbers()
    report_math()
    building_and_kappa()
    with tempfile.TemporaryDirectory() as d:
        judge_paths(pathlib.Path(d))
        answers_resume(pathlib.Path(d))
    print("selftest ok")
    return 0
