// Requests: search, filter by target or tier, export CSV.
import React from "react";
import { Card, Table } from "./components.jsx";

const CSV_HEAD = "id,time,target,tier,model,reason,failed_over,latency_ms,ttfb_ms,prompt_tokens,completion_tokens,tokens_estimated,saved_usd,spent_usd,classifier_score,outcome,status";

const exportCsv = (rows) => {
  // A missing figure is an empty cell, never 0: no prices means no saving, not a $0 one.
  const body = rows.map((r) =>
    [r.id, new Date(r.ts).toISOString(), r.target, r.tier, r.model, r.reason,
     r.failed_over, r.total_ms, r.ttfb_ms ?? "", r.prompt_tokens ?? "",
     r.completion_tokens ?? "", r.tokens_estimated, r.saved_usd ?? "",
     r.spent_usd ?? "", r.classifier_score ?? "", r.outcome, r.status].join(",")
  );
  const url = URL.createObjectURL(new Blob([[CSV_HEAD, ...body].join("\n")], { type: "text/csv" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = "slm-router-requests.csv";
  a.click();
  // Released once the download has started; revoking at once can cancel it in some browsers.
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};

// The search and filter live in App, so they survive a switch to another view and back.
export default function RequestsView({ rows, onPick, q, setQ, tierFilter, setTierFilter }) {
  const tierNames = [...new Set(rows.map((r) => r.tier))];
  const filtered = rows.filter(
    (r) =>
      (tierFilter === "all" || r.tier === tierFilter || r.target === tierFilter) &&
      (r.prompt + r.id + r.tier + r.reason + r.model).toLowerCase().includes(q.toLowerCase())
  );

  return (
    <Card>
      <div className="tools">
        <input
          placeholder="Search prompt, ID, tier, reason, model…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        <div className="seg">
          {/* Setup names its tiers "local" and "cloud", the same as the targets: list each once. */}
          {[...new Set(["all", "local", "cloud", ...tierNames])].map((f) => (
            <button key={f} className={tierFilter === f ? "on" : ""}
              onClick={() => setTierFilter(f)}>
              {f === "all" ? "All" : f}
            </button>
          ))}
        </div>
        <button className="pill ghost" onClick={() => exportCsv(filtered)}>↓ CSV</button>
      </div>
      {filtered.length
        ? <Table rows={filtered.slice(0, 150)} onPick={onPick} full />
        : <p className="empty">No requests match. Clear the search or switch the filter.</p>
      }
    </Card>
  );
}
