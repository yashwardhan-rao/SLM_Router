// Run with `npm test` (node's built-in runner; no dependencies).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fmtMs, fmtUsd, isError, p50, p95, pct, sumSaved, sumSpent } from "./format.js";

test("percentiles are nearest-rank, as `slm-router stats` computes them", () => {
  assert.equal(p50([]), null);
  assert.equal(p50([7]), 7);
  assert.equal(p50([4, 1, 3, 2]), 2);
  assert.equal(p95([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), 10);
  assert.equal(p95(Array.from({ length: 100 }, (_, i) => i + 1)), 95);
});

test("money sums are null when no row has a figure, never an invented $0", () => {
  assert.equal(sumSaved([{ saved_usd: null }, {}]), null);
  assert.equal(sumSpent([{ spent_usd: null }]), null);
  assert.equal(sumSaved([{ saved_usd: 0.25 }, { saved_usd: null }, { saved_usd: 0.5 }]), 0.75);
  assert.equal(sumSpent([{ spent_usd: 0 }]), 0);
  assert.equal(fmtUsd(null, 4), "n/a");
  assert.equal(fmtUsd(5.0999999999999995e-6, 6), "$0.000005");
});

test("a client disconnect is not an error, as stats counts it", () => {
  assert.equal(isError({ outcome: "ok" }), false);
  assert.equal(isError({ outcome: "client_disconnect" }), false);
  assert.equal(isError({ outcome: "upstream_error" }), true);
});

test("small formatters", () => {
  assert.equal(fmtMs(null), "n/a");
  assert.equal(fmtMs(999), "999 ms");
  assert.equal(fmtMs(6700), "6.7 s");
  assert.equal(pct(1, 3), 33);
  assert.equal(pct(1, 0), 0);
});
