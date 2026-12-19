// Overview: the KPI rows, three charts and the latest requests.
import React, { useMemo } from "react";
import {
  AreaChart, Area, BarChart, Bar, PieChart, Pie, Cell,
  XAxis, YAxis, Tooltip, ResponsiveContainer, CartesianGrid,
} from "recharts";
import { C, fmtMs, fmtUsd, pct, p50, p95 } from "./format.js";
import { Card, Kpi, LightTooltip, Table } from "./components.jsx";

export default function OverviewView({ rows, stats, reasonCounts, onPick }) {
  // Time series (for overview chart)
  const series = useMemo(() => {
    const buckets = new Map();
    rows.forEach((r) => {
      // Keyed by the minute since the epoch, so the same clock minute on two days stays apart.
      const k = Math.floor(r.ts / 60000);
      const t = new Date(k * 60000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
      const b = buckets.get(k) || { k, t, local: 0, cloud: 0, latency: 0, c: 0 };
      if (r.target === "local") b.local++;
      else b.cloud++;
      b.latency += r.total_ms;
      b.c++;
      buckets.set(k, b);
    });
    return [...buckets.values()]
      .sort((a, b) => a.k - b.k)
      .map((b) => ({ ...b, latency: Math.round(b.latency / b.c) }))
      .slice(-16);
  }, [rows]);

  // Per-tier latency for bar chart
  const tierLatency = useMemo(() => {
    const m = {};
    rows.forEach((r) => {
      m[r.tier] = m[r.tier] || { tier: r.tier, lats: [] };
      m[r.tier].lats.push(r.total_ms);
    });
    return Object.values(m).map((t) => ({ tier: t.tier, p50: p50(t.lats), p95: p95(t.lats) }));
  }, [rows]);

  return (
    <>
      {/* Row 1: Primary KPIs */}
      <section className="kpis">
        <Kpi label="Recent Requests"   value={stats.n} />
        <Kpi label="Routed Local"      value={pct(stats.local, stats.n) + "%"} />
        <Kpi label="Failovers"         value={stats.failovers}
             accent={stats.failovers > 0 ? "warn" : "ok"} />
        <Kpi label="Cloud Spend (measured)" value={fmtUsd(stats.spentUsd, 4)} />
        <Kpi label="Cost Saved (estimate)" value={fmtUsd(stats.savedUsd, 4)} hero />
      </section>

      {/* Row 2: Secondary KPIs */}
      <section className="kpis" style={{ marginBottom: 14 }}>
        <Kpi label="Tokens Kept Local" value={stats.tokensLocal.toLocaleString()} small />
        <Kpi label="Local p50 / p95"
             value={`${fmtMs(stats.local_p50)} / ${fmtMs(stats.local_p95)}`} small />
        <Kpi label="Cloud p50 / p95"
             value={`${fmtMs(stats.cloud_p50)} / ${fmtMs(stats.cloud_p95)}`} small />
        <Kpi label="Errors / Disconnects"
             value={`${stats.errors} / ${stats.disconnects}`} small
             accent={stats.errors > 0 ? "warn" : "ok"} />
      </section>

      <section className="grid">
        <Card title="Requests over time" wide>
          <ResponsiveContainer width="100%" height={230}>
            <AreaChart data={series} margin={{ top: 4, right: 4, left: 0, bottom: 0 }}>
              <defs>
                <linearGradient id="gLocal" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%"   stopColor={C.lime}  stopOpacity={0.6} />
                  <stop offset="100%" stopColor={C.lime}  stopOpacity={0.02} />
                </linearGradient>
                <linearGradient id="gCloud" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%"   stopColor={C.black} stopOpacity={0.15} />
                  <stop offset="100%" stopColor={C.black} stopOpacity={0} />
                </linearGradient>
              </defs>
              <CartesianGrid strokeDasharray="3 3" vertical={false} stroke={C.grid} />
              <XAxis dataKey="t" tickLine={false} axisLine={false} fontSize={11} tick={{ fill: C.muted }} />
              <YAxis tickLine={false} axisLine={false} fontSize={11} width={36} tick={{ fill: C.muted }} />
              <Tooltip content={<LightTooltip />} />
              <Area type="monotone" dataKey="local" name="Local" stackId="1"
                stroke={C.lime} fill="url(#gLocal)" strokeWidth={2.5} />
              <Area type="monotone" dataKey="cloud" name="Cloud" stackId="1"
                stroke={C.black} fill="url(#gCloud)" strokeWidth={2} />
            </AreaChart>
          </ResponsiveContainer>
          <div className="legend">
            <span><i style={{ background: C.lime }} />Local — {stats.local}</span>
            <span><i style={{ background: C.black }} />Cloud — {stats.cloud}</span>
          </div>
        </Card>

        <Card title="Routing reasons">
          <ResponsiveContainer width="100%" height={200}>
            <PieChart>
              <Pie data={reasonCounts} dataKey="count" nameKey="label"
                innerRadius={52} outerRadius={82} paddingAngle={3} strokeWidth={0}>
                {reasonCounts.map((r) => <Cell key={r.reason} fill={r.color} />)}
              </Pie>
              <Tooltip content={<LightTooltip />} />
            </PieChart>
          </ResponsiveContainer>
          <div className="legend reason-legend">
            {reasonCounts.slice(0, 4).map((r) => (
              <span key={r.reason}>
                <i style={{ background: r.color }} />{r.label} ({r.count})
              </span>
            ))}
          </div>
        </Card>

        <Card title="Latency by tier — p50 / p95 (ms)">
          <ResponsiveContainer width="100%" height={200}>
            <BarChart data={tierLatency} margin={{ top: 4, right: 4, left: 0, bottom: 0 }}>
              <CartesianGrid strokeDasharray="3 3" vertical={false} stroke={C.grid} />
              <XAxis dataKey="tier" tickLine={false} axisLine={false} fontSize={11} tick={{ fill: C.muted }} />
              <YAxis tickLine={false} axisLine={false} fontSize={11} width={48} tick={{ fill: C.muted }} />
              <Tooltip content={<LightTooltip />} />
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
