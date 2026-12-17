"""Halve a batch on a too-long error until it fits; shared by judge.py users (bakeoff, outcome_bench)."""
import io
import re
import sys
import urllib.error


def too_long(e):
    """413, or a 400 whose body names length, tokens or context: smaller input can fix it."""
    return e.code == 413 or (e.code == 400 and re.search(rb"too long|too large|token|context|length", e.read(), re.I))


def split_retry(fn, items):
    """fn(items) -> {index: verdict}. A too-long error or bad reply halves the batch; a lone item is skipped
    (the next run retries it). Other errors (401, an exhausted 429) still raise."""
    try:
        return fn(items)
    except urllib.error.HTTPError as e:
        if not too_long(e):
            raise
    except RuntimeError:
        pass
    if len(items) < 2:
        print("judge could not grade one item; skipped", file=sys.stderr, flush=True)
        return {}
    mid = len(items) // 2
    return {**split_retry(fn, items[:mid]), **{i + mid: v for i, v in split_retry(fn, items[mid:]).items()}}


def self_check():
    def big(xs):  # a judge that rejects batches over 2 as too long
        if len(xs) > 2:
            raise urllib.error.HTTPError("u", 413, "big", {}, io.BytesIO(b""))
        return dict(enumerate(xs))
    assert split_retry(big, list(range(5))) == {i: i for i in range(5)}
    body = io.BytesIO(b'{"error": "maximum context length exceeded"}')
    assert too_long(urllib.error.HTTPError("u", 400, "bad", {}, body))
    assert not too_long(urllib.error.HTTPError("u", 401, "no", {}, io.BytesIO(b"token")))


if __name__ == "__main__":
    self_check()
    print("ok")
