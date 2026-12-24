// Models: one card per tier, then the routing reasons table.
import React, { useMemo } from "react";
import { C, byTier, fmtMs, fmtUsd, isError, p50, p95, pct, reasonStyle, sumSaved, sumSpent } from "./format.js";
import { Card } from "./components.jsx";

export default function ModelsView({ rows, stats, reasonCounts }) {
  const tiers = useMemo(() => {
    const m = {};
    rows.forEach((r) => {
      const k = r.tier;
      m[k] = m[k] || { tier: r.tier, model: r.model, target: r.target,
        calls: 0, lat: [], ttfb: [], errors: 0, rows: [],
        promptTok: 0, compTok: 0, estimated: 0 };
      m[k].calls++;
      m[k].lat.push(r.total_ms);
      if (r.ttfb_ms) m[k].ttfb.push(r.ttfb_ms);
      if (isError(r)) m[k].errors++;
      m[k].rows.push(r);
      m[k].promptTok += r.prompt_tokens || 0;
      m[k].compTok   += r.completion_tokens || 0;
      if (r.tokens_estimated) m[k].estimated++;
    });
    return Object.values(m).sort(byTier);
  }, [rows]);

  return (
    <>
      <section className="grid">
        {tiers.map((t) => { const local = t.target === "local"; return (
          <Card key={t.tier}>
            <span className="model-name-tag">{t.tier}</span>
            <div className="tier-model-name">{t.model}</div>
            <div className="mstat"><span>Target</span>
              <b><span className={"tag " + t.target}>{t.target}</span></b></div>
            <div className="mstat"><span>Calls</span><b>{t.calls}</b></div>
            <div className="mstat"><span>p50 / p95 latency</span>
              <b>{fmtMs(p50(t.lat))} / {fmtMs(p95(t.lat))}</b></div>
            <div className="mstat"><span>TTFB p50</span>
              <b>{t.ttfb.length ? fmtMs(p50(t.ttfb)) : "—"}</b></div>
            <div className="mstat"><span>Error rate</span>
              <b style={{ color: t.errors / t.calls > 0.05 ? C.red : C.green }}>
                {pct(t.errors, t.calls)}%
              </b></div>
            <div className="mstat"><span>Tokens (in / out)</span>
              <b>{t.promptTok.toLocaleString()} / {t.compTok.toLocaleString()}</b></div>
            <div className="mstat"><span>Tokens estimated</span>
              <b>{t.estimated}</b></div>
            <div className="mstat"><span>Spent USD (measured)</span>
              <b>{local ? "n/a" : fmtUsd(sumSpent(t.rows))}</b></div>
            <div className="mstat"><span>Saved USD (estimate)</span>
              <b>{local ? fmtUsd(sumSaved(t.rows)) : "n/a"}</b></div>
          </Card>
        ); })}
      </section>

      <Card title="Routing reasons breakdown" style={{ marginTop: 14 }}>
        <div className="tw">
          <table>
            <thead><tr>
              <th>Reason</th><th>Description</th><th>Count</th><th>Share</th>
            </tr></thead>
            <tbody>
              {reasonCounts.map((r) => (
                <tr key={r.reason}>
                  <td><span className="reason-tag" style={reasonStyle(r.reason, "22", "44")}>{r.reason}</span></td>
                  <td style={{ color: C.muted }}>{r.label}</td>
                  <td><strong>{r.count}</strong></td>
                  <td>
                    <div className="reason-bar-wrap">
                      <div className="reason-bar" style={{ width: pct(r.count, stats.n) + "%", background: r.color }} />
                      <span>{pct(r.count, stats.n)}%</span>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Card>
    </>
  );
}
