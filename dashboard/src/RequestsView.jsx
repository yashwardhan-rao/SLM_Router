// Requests: search, filter by target or tier, export CSV.
import React from "react";
import { Card, Table } from "./components.jsx";
import { byTier, cleanNum, toCsv } from "./format.js";

const CSV_HEAD = ["id", "time", "target", "tier", "model", "reason", "failed_over", "latency_ms",
  "ttfb_ms", "prompt_tokens", "completion_tokens", "tokens_estimated", "saved_usd", "spent_usd",
  "classifier_score", "outcome", "status"];

// The CSV text for these rows. A missing figure is an empty cell, never 0: no prices means no
// saving, not a $0 one.
const csvFor = (rows) => toCsv(CSV_HEAD, rows.map((r) =>
  [r.id, new Date(r.ts).toISOString(), r.target, r.tier, r.model, r.reason,
   r.failed_over, r.total_ms, r.ttfb_ms, r.prompt_tokens, r.completion_tokens,
   r.tokens_estimated, cleanNum(r.saved_usd), cleanNum(r.spent_usd), r.classifier_score, r.outcome, r.status]));

const exportCsv = (rows, demo) => {
  const url = URL.createObjectURL(new Blob([csvFor(rows)], { type: "text/csv" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = demo ? "slm-router-demo.csv" : "slm-router-requests.csv";
  a.click();
  // Released once the download has started; revoking at once can cancel it in some browsers.
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};

// The search and filter live in App, so they survive a switch to another view and back.
export default function RequestsView({ rows, demo, onPick, q, setQ, tierFilter, setTierFilter }) {
  const tierNames = [...new Map(rows.map((r) => [r.tier, r])).values()].sort(byTier).map((r) => r.tier);
  const filtered = rows.filter(
    (r) =>
      (tierFilter === "all" || r.tier === tierFilter || r.target === tierFilter) &&
      [r.prompt, r.id, r.tier, r.reason, r.model].join(" ").toLowerCase().includes(q.toLowerCase())
  );

  return (
    <Card>
      <div className="tools">
        <input
          aria-label="Search requests"
          placeholder={rows.some((r) => r.prompt) ? "Search prompt, ID, tier, reason, model…" : "Search ID, tier, reason, model…"}
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        <div className="seg">
          {/* Setup names its tiers "local" and "cloud", the same as the targets: list each once. */}
          {[...new Set(["all", "local", "cloud", ...tierNames])].map((f) => (
            <button key={f} className={tierFilter === f ? "on" : ""} aria-pressed={tierFilter === f}
              onClick={() => setTierFilter(f)}>
              {f === "all" ? "All" : f}
            </button>
          ))}
        </div>
        <button className="pill ghost" onClick={() => exportCsv(filtered, demo)}>↓ CSV</button>
      </div>
      {filtered.length
        ? <Table rows={filtered.slice(0, 150)} onPick={onPick} full />
        : <p className="empty">{rows.length
          ? "No requests match. Clear the search or switch the filter."
          : "No requests yet."}</p>
      }
      {filtered.length > 150 && (
        <p className="empty">Showing the newest 150 of {filtered.length}. Search to narrow them, or export all as CSV.</p>
      )}
    </Card>
  );
}
