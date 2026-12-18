import argparse
import pathlib
import sys

from . import answer, audit, build, common as c, grade, report, route, selftest


def main():
    ap = argparse.ArgumentParser(prog="outcome_bench", description=__doc__ or "Outcome-labelled routing benchmark.")
    sub = ap.add_subparsers(dest="stage", required=True)

    def stage(name, fn, help_):
        p = sub.add_parser(name, help=help_)
        p.set_defaults(fn=fn)
        if name != "build":
            p.add_argument("--out", type=pathlib.Path, default=c.ROOT / "outcome_out", help="cache directory (default: outcome_out)")
        return p

    p = stage("build", build.run, "sample the fixture (offline, deterministic)")
    p.add_argument("--dolly", required=True, help="databricks-dolly-15k.jsonl")
    p.add_argument("--gsm8k", required=True, help="GSM8K test.jsonl")
    p.add_argument("--max-chars", type=int, default=6000, help="drop Dolly prompts longer than this")
    answer.add_args(stage("answer", answer.run, "one model answers every prompt"))
    grade.add_args(stage("grade", grade.run, "grade one answer set"))
    p = stage("route", route.run, "run the router binary on every prompt")
    p.add_argument("--config", default=str(c.ROOT / "slm-router.example.toml"))
    p.add_argument("--name", help="cache name (default: the config file's stem)")
    p = stage("report", report.run, "compare routers on a split")
    p.add_argument("--split", choices=("dev", "test"), required=True)
    p.add_argument("--local", required=True, help="answer-set name of the local model")
    p.add_argument("--cloud", required=True, help="answer-set name of the cloud model")
    p.add_argument("--route", required=True, help="route cache name (see route --name)")
    p.add_argument("--allow-partial", action="store_true", help="drop rows missing a grade or decision instead of exiting")
    stage("labels", audit.labels, "dev rows as slm-router calibrate --labels input").add_argument("--local", required=True)
    p = stage("audit", audit.audit, "sample judged Dolly rows for a human to re-grade")
    p.add_argument("--name", required=True)
    p.add_argument("--n", type=int, default=40)
    p = stage("kappa", audit.kappa, "agreement of human verdicts with the judge")
    p.add_argument("--name", required=True)
    p.add_argument("--human", required=True, help='JSON file {"<id>": "PASS" | "FAIL"}')
    stage("selftest", lambda a: selftest.run(), "offline checks with fake answers")
    args = ap.parse_args()
    sys.exit(args.fn(args) or 0)
