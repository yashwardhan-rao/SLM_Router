// Overview: the KPI rows, three charts and the latest requests.
import React, { useMemo } from "react";
import {
  BarChart, Bar, XAxis, YAxis, Tooltip, ResponsiveContainer, CartesianGrid,
} from "recharts";
import { C, bucketSeries, byTier, fmtMs, fmtUsd, pct, p50, p95 } from "./format.js";
import { Card, KpiRow, LightTooltip, Table } from "./components.jsx";

// One labelled bar per reason, its length the reason's share of all rows. Bars, not a donut:
// there can be a dozen reasons, more than colours can tell apart, and the label names each one.
const ReasonBars = ({ reasonCounts, n }) => (
  <div style={{ display: "grid", gap: 10 }}>
    {reasonCounts.map((r) => (
      <div key={r.reason} title={r.reason} style={{ fontSize: 12.5 }}>
        <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
          <span style={{ fontWeight: 600 }}>{r.label}</span>
          <span style={{ color: C.muted, fontWeight: 600 }}>{r.count} · {pct(r.count, n)}%</span>
        </div>
        <div style={{ height: 6, borderRadius: 3, background: "rgba(0,0,0,0.06)" }}>
          <div style={{ width: pct(r.count, n) + "%", minWidth: 2, height: "100%", borderRadius: 3, background: C.black }} />
        </div>
      </div>
    ))}
  </div>
);

export default function OverviewView({ rows, stats, reasonCounts, onPick }) {
  const series = useMemo(() => bucketSeries(rows), [rows]);
  // Green "all clear" only when there are requests to be clear about.
  const accent = (bad) => (bad > 0 ? "warn" : stats.n ? "ok" : undefined);

  // Per-tier latency for bar chart
  const tierLatency = useMemo(() => {
    const m = {};
    rows.forEach((r) => {
      m[r.tier] = m[r.tier] || { tier: r.tier, target: r.target, lats: [] };
      m[r.tier].lats.push(r.total_ms);
    });
    return Object.values(m).sort(byTier).map((t) => ({ tier: t.tier, p50: p50(t.lats), p95: p95(t.lats) }));
  }, [rows]);

  return (
    <>
      <KpiRow items={[
        ["Recent Requests", stats.n],
        ["Routed Local", stats.n ? pct(stats.local, stats.n) + "%" : "n/a"],
        ["Failovers", stats.failovers, { accent: accent(stats.failovers) }],
        ["Cloud Spend (measured)", fmtUsd(stats.spentUsd)],
        ["Cost Saved (estimate)", fmtUsd(stats.savedUsd), { hero: true }],
      ]} />
      <KpiRow small style={{ marginBottom: 14 }} items={[
        ["Tokens Kept Local", stats.tokensLocal.toLocaleString()],
        ["Local p50 / p95", `${fmtMs(stats.local_p50)} / ${fmtMs(stats.local_p95)}`],
        ["Cloud p50 / p95", `${fmtMs(stats.cloud_p50)} / ${fmtMs(stats.cloud_p95)}`],
        ["Errors / Disconnects", `${stats.errors} / ${stats.disconnects}`,
          { accent: accent(stats.errors) }],
      ]} />

      <section className="grid">
        <Card title={`Requests per ${series.unit}`} wide>
          <ResponsiveContainer width="100%" height={230}>
            <BarChart data={series.points} margin={{ top: 4, right: 4, left: 0, bottom: 0 }}>
              <CartesianGrid strokeDasharray="3 3" vertical={false} stroke={C.grid} />
              <XAxis dataKey="t" tickLine={false} axisLine={false} fontSize={11} tick={{ fill: C.muted }} minTickGap={16} />
              <YAxis tickLine={false} axisLine={false} fontSize={11} width={36} tick={{ fill: C.muted }} allowDecimals={false} />
              <Tooltip content={<LightTooltip />} cursor={{ fill: "rgba(0,0,0,0.04)" }} />
              <Bar dataKey="local" name="Local" stackId="1" fill={C.lime} stroke="#fff" strokeWidth={1} />
              <Bar dataKey="cloud" name="Cloud" stackId="1" fill={C.black} stroke="#fff" strokeWidth={1} />
            </BarChart>
          </ResponsiveContainer>
          <div className="legend">
            <span><i style={{ background: C.lime }} />Local — {stats.local}</span>
            <span><i style={{ background: C.black }} />Cloud — {stats.cloud}</span>
          </div>
        </Card>

        <Card title="Routing reasons">
          <ReasonBars reasonCounts={reasonCounts} n={stats.n} />
        </Card>

        <Card title="Latency by tier — p50 / p95 (ms)">
          <ResponsiveContainer width="100%" height={200}>
            <BarChart data={tierLatency} margin={{ top: 4, right: 4, left: 0, bottom: 0 }}>
              <CartesianGrid strokeDasharray="3 3" vertical={false} stroke={C.grid} />
              <XAxis dataKey="tier" tickLine={false} axisLine={false} fontSize={11} tick={{ fill: C.muted }} />
              <YAxis tickLine={false} axisLine={false} fontSize={11} width={48} tick={{ fill: C.muted }} />
              <Tooltip content={<LightTooltip />} cursor={{ fill: "rgba(0,0,0,0.04)" }} />
              <Bar dataKey="p50" name="p50 ms" fill={C.lime}  radius={[4, 4, 0, 0]} />
              <Bar dataKey="p95" name="p95 ms" fill={C.black} radius={[4, 4, 0, 0]} />
            </BarChart>
          </ResponsiveContainer>
          <div className="legend">
            <span><i style={{ background: C.lime }} />p50</span>
            <span><i style={{ background: C.black }} />p95</span>
          </div>
        </Card>

        <Card title="Latest requests" wide>
          <Table rows={rows.slice(0, 8)} onPick={onPick} />
        </Card>
      </section>
    </>
  );
}
