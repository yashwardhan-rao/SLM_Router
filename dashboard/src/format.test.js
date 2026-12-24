// Run with `npm test` (node's built-in runner; no dependencies).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  backendStatus, bucketSeries, byTier, cleanNum, healthTiers, fmtMs, fmtTime, fmtUsd, isError, p50, p95, pct, sumSaved, sumSpent, toCsv,
} from "./format.js";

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
  assert.equal(fmtUsd(null), "n/a");
  assert.equal(fmtUsd(5.0999999999999995e-6), "$0.000005");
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
  assert.equal(pct(1, 3), 33.3);
  assert.equal(pct(10, 13), 76.9);
  assert.equal(pct(1, 0), 0);
  // A saving too small for four decimals still shows, as stats prints it.
  assert.equal(fmtUsd(0.00002), "$0.000020");
});

test("a row from another day shows its date", () => {
  const now = new Date(2026, 11, 20, 1, 0).getTime();
  assert.doesNotMatch(fmtTime(now - 60000, now), /20/);
  assert.match(fmtTime(new Date(2026, 11, 18, 23, 27).getTime(), now), /18/);
});

test("CSV cells with a comma, quote or newline are quoted", () => {
  assert.equal(toCsv(["a", "b"], [[1, null], ['x,"y"', "z\nw"]]), 'a,b\n1,\n"x,""y""","z\nw"');
});

test("the time series has every bucket from the oldest row to the newest", () => {
  const at = (h, m, target = "local") => ({ ts: new Date(2026, 11, 19, h, m).getTime(), target });
  const s = bucketSeries([at(10, 0), at(10, 3, "cloud"), at(10, 3)]);
  assert.equal(s.unit, "minute");
  assert.deepEqual(s.points.map((p) => [p.local, p.cloud]), [[1, 0], [0, 0], [0, 0], [1, 1]]);
  // 26 hours apart: hour buckets, so the gap is 24 empty hours, not one tick, and no label repeats.
  const d = bucketSeries([{ ts: new Date(2026, 11, 17, 23, 27).getTime(), target: "cloud" }, at(1, 10)]);
  assert.equal(d.unit, "hour");
  assert.equal(d.points.length, 27);
  assert.deepEqual([d.points[0].cloud, d.points[26].local], [1, 1]);
  assert.equal(d.points.reduce((n, p) => n + p.local + p.cloud, 0), 2);
  assert.equal(new Set(d.points.map((p) => p.t)).size, 27);
  // A month apart: day buckets, starting at local midnight.
  const m = bucketSeries([{ ts: new Date(2026, 10, 19, 13, 0).getTime(), target: "cloud" }, at(1, 10)]);
  assert.equal(m.unit, "day");
  assert.equal(m.points.length, 31);
  assert.deepEqual(bucketSeries([]).points, []);
});

test("tiers keep one order: local first, then by name", () => {
  const t = (tier, target) => ({ tier, target });
  const order = [t("top", "cloud"), t("small", "local"), t("mid", "cloud")].sort(byTier).map((x) => x.tier);
  assert.deepEqual(order, ["small", "mid", "top"]);
});

test("only a real /health body gives breaker states", () => {
  const tiers = [{ name: "local", circuit: "open" }, { name: "cloud", circuit: "half_open" }];
  assert.deepEqual(healthTiers({ status: "ok", tiers }), tiers);
  // Vite's own index.html fallback, a pre-1.4.0 error body, or a state this dashboard cannot name.
  assert.equal(healthTiers(null), null);
  assert.equal(healthTiers({ error: { message: "not found" } }), null);
  assert.equal(healthTiers({ tiers: [{ name: "local", circuit: "melted" }] }), null);
});

test("money loses its float noise but not its digits", () => {
  assert.equal(cleanNum(0.0000032999999999999997), 0.0000033);
  assert.equal(cleanNum(0.123456789012345), 0.123456789012);
  assert.equal(cleanNum(null), null);
  assert.equal(toCsv(["a"], [[cleanNum(0.0000032999999999999997)]]), "a\n0.0000033");
});

test("the status says paused over live, and names demo and error states", () => {
  const s = (o) => backendStatus({ hasRows: false, ...o });
  assert.deepEqual(s({ paused: true, live: true }), ["Paused", "paused"]);
  assert.deepEqual(s({ live: true }), ["Live backend", "live"]);
  assert.equal(s({ err: "bad key" })[0], "Router error: bad key");
  assert.equal(s({ everLive: true })[0], "Router unreachable");
  assert.equal(s({ hasRows: true })[0], "Demo data");
  assert.equal(s({})[0], "Connecting…");
});
