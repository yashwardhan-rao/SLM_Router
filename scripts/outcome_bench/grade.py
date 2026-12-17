"""grade: GSM8K by exact match on the last number (no LLM); Dolly by an LLM judge that sees the reference answer."""
import json
import re

import judge

from . import common as c

RULE = """You grade an assistant's answer to a user request against a reference answer written by a human.
PASS if the candidate is correct and adequately answers the request. FAIL if it states anything wrong, ignores the
request, or is mostly empty. For open-ended requests (brainstorming, creative writing, open questions) PASS if the
candidate reasonably fulfils the request: the reference is one acceptable answer, not the only one. For
extraction, classification and closed questions, the candidate must agree with the reference on the facts.
Grade every item independently. Return one {{"id", "grade"}} entry per item, grade PASS or FAIL.

{items}"""
NUMBER = re.compile(r"(?<![\w.])[-−]?\$?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?")


def last_number(text):
    """The last number in `text` as a float (commas, $, a trailing .0 handled), or None."""
    found = NUMBER.findall(text or "")
    if not found:
        return None
    return float(found[-1].replace(",", "").replace("$", "").replace("−", "-"))


def gsm_pass(answer, reference):
    got = last_number(answer)
    return got is not None and abs(got - float(reference)) < 1e-6


def judge_call(args, rows_answers):
    """[(row, answer)] -> {index: 'PASS'|'FAIL'} in one judge call."""
    items = [{"id": str(i), "question": r["prompt"], "reference": r["reference"], "answer": a}
             for i, (r, a) in enumerate(rows_answers)]
    reply = judge.ask(args.judge_base, args.judge_model, RULE.format(items=json.dumps(items, ensure_ascii=False, indent=1)),
                      args.judge_tokens, args.judge_key, schema=judge.SCHEMA, effort=args.judge_effort)
    return {i: "PASS" if v == "local" else "FAIL" for i, v in judge.verdicts(reply, len(items)).items()}


def pre_grade(r, text):
    """(grade, grader, extracted) when no LLM is needed, else None. A looped or empty answer always fails."""
    if not text.strip() or text == judge.LOOPED:
        return "FAIL", "auto", None
    if r["source"] == "gsm8k":
        return ("PASS" if gsm_pass(text, r["reference"]) else "FAIL"), "exact-match", last_number(text)
    return None


def grade_set(args, rows, answers, path, ask_judge):
    """Grade every answered row not yet in `path`; returns {id: row}. ask_judge(batch) -> {index: grade}."""
    done = c.load_last(path)
    todo = []
    for r in rows:
        a = answers.get(r["id"])
        if r["id"] in done or a is None or "error" in a:
            continue
        pre = pre_grade(r, a["text"])
        if pre:
            row = {"id": r["id"], "grade": pre[0], "judge": pre[1], "got": pre[2]}
            c.append(path, row)
            done[r["id"]] = row
        else:
            todo.append((r, a["text"]))
    for part in judge.chunks(todo, args.judge_batch):
        got = judge.split_retry(ask_judge, part)
        for i, (r, _) in enumerate(part):
            if i in got:  # an ungraded item is retried on the next run
                row = {"id": r["id"], "grade": got[i], "judge": args.judge_model}
                c.append(path, row)
                done[r["id"]] = row
        print(f"graded {len(done)}/{len(rows)}", flush=True)
    return done


def run(args):
    judge.PACE[0] = args.pace
    args.out.mkdir(parents=True, exist_ok=True)
    answers = c.load_last(args.out / f"answers_{args.name}.jsonl")
    done = grade_set(args, c.bench_rows(), answers, args.out / f"grades_{args.name}.jsonl",
                     lambda part: judge_call(args, part))
    left = sum("error" not in a for a in answers.values()) - len(done)
    print(f"{len(done)} graded; {left} answers still ungraded" if left else f"{len(done)} graded")
    return 0


def add_args(ap):
    ap.add_argument("--name", required=True, help="the answer set to grade")
    judge.add_args(ap)
    ap.set_defaults(judge_batch=6, judge_tokens=1024)
