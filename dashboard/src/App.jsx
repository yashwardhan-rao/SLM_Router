import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  AreaChart, Area, BarChart, Bar, PieChart, Pie, Cell,
  XAxis, YAxis, Tooltip, ResponsiveContainer, CartesianGrid, Legend,
} from "recharts";
import { demoRequests, makeRequest, fetchRequests } from "./api.js";
import "./styles.css";

// ── Colors ────────────────────────────────────────────────────────────────────
const C = {
  lime:    "#b5f23d",
  black:   "#0a0a0a",
  green:   "#22c55e",
  red:     "#ef4444",
  amber:   "#f59e0b",
  sky:     "#38bdf8",
  purple:  "#a78bfa",
  muted:   "#9ca3af",
  grid:    "rgba(0,0,0,0.05)",
};

// Reason → human label + color
const REASON_META = {
  default:          { label: "Default (local)",   color: C.lime   },
  pinned:           { label: "Session pinned",    color: C.green  },
  classifier:       { label: "Classifier → cloud",color: C.purple },
  complexity:       { label: "Keyword cues",      color: C.sky    },
  context:          { label: "Context overflow",  color: C.amber  },
  capability:       { label: "Tools/images",      color: "#fb923c"},
  forced:           { label: "Forced by client",  color: "#64748b"},
  circuit_open:     { label: "Circuit open",      color: C.red    },
  local_unavailable:{ label: "Local down",        color: C.red    },
  tier_unavailable: { label: "Tier unavailable",  color: "#dc2626"},
  stateful:         { label: "Stateful (/responses)", color: C.sky},
  policy:           { label: "Policy",            color: "#64748b"},
};

// Helpers
const fmtMs  = (ms) => ms == null ? "n/a" : ms >= 1000 ? (ms / 1000).toFixed(1) + " s" : ms + " ms";
const fmtTime = (t) =>
  new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);
// Nearest-rank, as `slm-router stats` computes it; null (shown "n/a") when there is nothing to rank.
const percentile = (arr, p) => {
  if (!arr.length) return null;
  const s = [...arr].sort((a, b) => a - b);
  return s[Math.max(1, Math.ceil(p * s.length)) - 1];
};
const p50 = (arr) => percentile(arr, 0.5);
const p95 = (arr) => percentile(arr, 0.95);
// `slm-router stats` counts a client disconnect apart from errors.
const isError = (r) => r.outcome !== "ok" && r.outcome !== "client_disconnect";
// Null when no row carries a price-based saving (no cloud prices configured), as stats shows it.
const sumSaved = (rs) => {
  const v = rs.map((r) => r.saved_usd).filter((x) => typeof x === "number");
  return v.length ? v.reduce((a, b) => a + b, 0) : null;
};
// Measured: each cloud row's own tokens at its tier's price, as /api/requests and stats price them.
const sumSpent = (rs) => {
  const v = rs.map((r) => r.spent_usd).filter((x) => typeof x === "number");
  return v.length ? v.reduce((a, b) => a + b, 0) : null;
};
const fmtUsd = (v, d) => (v == null ? "n/a" : "$" + v.toFixed(d));

// Custom tooltip
const LightTooltip = ({ active, payload, label }) => {
  if (!active || !payload?.length) return null;
  return (
    <div style={{
      background: "#fff", border: "1.5px solid rgba(0,0,0,0.08)",
      borderRadius: 12, padding: "10px 14px", fontSize: 13,
      boxShadow: "0 4px 20px rgba(0,0,0,0.1)",
    }}>
      {label && <p style={{ marginBottom: 6, color: "#9ca3af", fontSize: 11, fontWeight: 700, textTransform: "uppercase" }}>{label}</p>}
      {payload.map((p) => (
        <p key={p.dataKey ?? p.name} style={{ margin: "2px 0", fontWeight: 600 }}>
          <span style={{ color: C.muted }}>{p.name ?? p.dataKey}: </span>
          <strong style={{ color: "#0a0a0a" }}>{p.value}</strong>
        </p>
      ))}
    </div>
  );
};

// SVG Icons
const Icons = {
  overview: <svg className="nav-icon" viewBox="0 0 20 20" fill="currentColor"><rect x="2" y="2" width="7" height="7" rx="1.5"/><rect x="11" y="2" width="7" height="7" rx="1.5"/><rect x="2" y="11" width="7" height="7" rx="1.5"/><rect x="11" y="11" width="7" height="7" rx="1.5"/></svg>,
  requests: <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M4 6h12M4 10h8M4 14h10"/></svg>,
  models:   <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="10" cy="4.5" r="1.8" fill="currentColor" stroke="none"/><circle cx="4.5" cy="14.5" r="1.8" fill="currentColor" stroke="none"/><circle cx="15.5" cy="14.5" r="1.8" fill="currentColor" stroke="none"/><path d="M10 6.3v4.2M8.6 10.5l-2.6 2.5M11.4 10.5l2.6 2.5"/></svg>,
  settings: <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="10" cy="10" r="2.5"/><path d="M10 2v2M10 16v2M2 10h2M16 10h2M4.2 4.2l1.4 1.4M14.4 14.4l1.4 1.4M4.2 15.8l1.4-1.4M14.4 5.6l1.4-1.4"/></svg>,
};

// ── Main App ──────────────────────────────────────────────────────────────────
export default function App() {
  const [rows, setRows]     = useState(() => demoRequests(80));
  const [live, setLive]     = useState(false);
  const [err, setErr]       = useState(null);
  const [paused, setPaused] = useState(false);
  const [view, setView]     = useState("overview");
  const [q, setQ]           = useState("");
  const [tierFilter, setTierFilter] = useState("all");
  const [sel, setSel]       = useState(null);

  // Set once the router has answered: from then on demo rows are never mixed into real ones.
  const everLive = useRef(false);

  useEffect(() => {
    if (paused) return;
    const tick = async () => {
      const r = await fetchRequests();
      setLive(r.live);
      setErr(r.error);
      if (r.live) {
        everLive.current = true;
        setRows(r.data);
      } else if (r.error) {
        // The router answered with an error (a wrong key, an unreadable log): show it, never demo rows.
        if (!everLive.current) setRows([]);
        everLive.current = true;
      } else if (!everLive.current) {
        setRows((p) => [makeRequest(), ...p].slice(0, 300));
      }
    };
    tick();
    const timer = setInterval(tick, 2500);
    return () => clearInterval(timer);
  }, [paused]);
  const backend = live ? "Live backend" : err ? `Router error: ${err}` : everLive.current ? "Router unreachable" : "Demo data";

  // ── Derived stats (matches `slm-router stats` over the same rows) ───────────
  const stats = useMemo(() => {
    const n          = rows.length;
    const local      = rows.filter((r) => r.target === "local").length;
    const cloud      = n - local;
    const failovers  = rows.filter((r) => r.failed_over).length;
    const errors     = rows.filter(isError).length;
    const disconnects= rows.filter((r) => r.outcome === "client_disconnect").length;
    const estimated  = rows.filter((r) => r.tokens_estimated).length;

    const tokensLocal = rows
      .filter((r) => r.target === "local")
      .reduce((s, r) => s + (r.prompt_tokens || 0) + (r.completion_tokens || 0), 0);

    const savedUsd = sumSaved(rows);
    const spentUsd = sumSpent(rows);

    // p50/p95 per target
    const localLat  = rows.filter((r) => r.target === "local").map((r) => r.total_ms);
    const cloudLat  = rows.filter((r) => r.target === "cloud").map((r) => r.total_ms);

    return {
      n, local, cloud, failovers, errors, disconnects, estimated,
      tokensLocal, savedUsd, spentUsd,
      local_p50: p50(localLat), local_p95: p95(localLat),
      cloud_p50: p50(cloudLat), cloud_p95: p95(cloudLat),
    };
  }, [rows]);

  // Routing reasons breakdown
  const reasonCounts = useMemo(() => {
    const m = {};
    rows.forEach((r) => { m[r.reason] = (m[r.reason] || 0) + 1; });
    return Object.entries(m)
      .map(([reason, count]) => ({
        reason,
        count,
        label: REASON_META[reason]?.label ?? reason,
        color: REASON_META[reason]?.color ?? "#64748b",
      }))
      .sort((a, b) => b.count - a.count);
  }, [rows]);

  // Tier breakdown
  const tierCounts = useMemo(() => {
    const m = {};
    rows.forEach((r) => { m[r.tier] = (m[r.tier] || 0) + 1; });
    return Object.entries(m).map(([tier, count]) => ({ tier, count }));
  }, [rows]);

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
    return Object.values(m).map((t) => ({
      tier: t.tier,
      p50: p50(t.lats),
      p95: p95(t.lats),
    }));
  }, [rows]);

  // Filtered requests list
  const tierNames = [...new Set(rows.map((r) => r.tier))];
  const filtered = rows.filter(
    (r) =>
      (tierFilter === "all" || r.tier === tierFilter || r.target === tierFilter) &&
      (r.prompt + r.id + r.tier + r.reason + r.model).toLowerCase().includes(q.toLowerCase())
  );

  const exportCsv = () => {
    const head = "id,time,target,tier,model,reason,failed_over,latency_ms,ttfb_ms,prompt_tokens,completion_tokens,tokens_estimated,saved_usd,spent_usd,classifier_score,outcome,status";
    const body = filtered.map((r) =>
      [r.id, new Date(r.ts).toISOString(), r.target, r.tier, r.model, r.reason,
       r.failed_over, r.total_ms, r.ttfb_ms ?? "", r.prompt_tokens ?? "",
       r.completion_tokens ?? "", r.tokens_estimated, r.saved_usd ?? 0,
       r.spent_usd ?? "", r.classifier_score ?? "", r.outcome, r.status].join(",")
    );
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([[head, ...body].join("\n")], { type: "text/csv" }));
    a.download = "slm-router-requests.csv";
    a.click();
  };

  const nav = [
    ["overview", "Overview",  Icons.overview],
    ["requests", "Requests",  Icons.requests],
    ["models",   "Models",    Icons.models],
    ["settings", "Settings",  Icons.settings],
  ];

  return (
    <div className="shell">
      {/* ── Sidebar ───────────────────────────────────────────── */}
      <aside className="side">
        <div className="brand">
          SLM<br />Router
          <em>v1</em>
          <span className="brand-accent" />
        </div>
        <nav>
          {nav.map(([k, label, icon]) => (
            <button key={k} className={view === k ? "on" : ""} onClick={() => setView(k)}>
              {icon}{label}
            </button>
          ))}
        </nav>
        <div className="vault">
          <span className={"dot " + (live ? "live" : "demo")} />
          {backend}
        </div>
      </aside>

      {/* ── Main ─────────────────────────────────────────────── */}
      <main>
        <header className="top">
          <div>
            <h1>{nav.find(([k]) => k === view)[1]}</h1>
            <p>OpenAI-compatible proxy · local-first routing · zero cloud spend on easy requests</p>
          </div>
          <button className="pill" onClick={() => setPaused((p) => !p)}>
            {paused ? "▶ Resume" : "⏸ Pause"}
          </button>
        </header>

        {/* ── OVERVIEW ─────────────────────────────────────── */}
        {view === "overview" && (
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

            {/* Charts grid */}
            <section className="grid">

              {/* Requests over time */}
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

              {/* Routing reasons donut */}
              <Card title="Routing reasons">
                <ResponsiveContainer width="100%" height={200}>
                  <PieChart>
                    <Pie
                      data={reasonCounts}
                      dataKey="count" nameKey="label"
                      innerRadius={52} outerRadius={82}
                      paddingAngle={3} strokeWidth={0}
                    >
                      {reasonCounts.map((r, i) => (
                        <Cell key={i} fill={r.color} />
                      ))}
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

              {/* Per-tier latency p50/p95 */}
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

              {/* Latest requests */}
              <Card title="Latest requests" wide>
                <Table rows={rows.slice(0, 8)} onPick={setSel} />
              </Card>
            </section>
          </>
        )}

        {/* ── REQUESTS ─────────────────────────────────────── */}
        {view === "requests" && (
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
              <button className="pill ghost" onClick={exportCsv}>↓ CSV</button>
            </div>
            {filtered.length
              ? <Table rows={filtered.slice(0, 150)} onPick={setSel} full />
              : <p className="empty">No requests match. Clear the search or switch the filter.</p>
            }
          </Card>
        )}

        {/* ── MODELS / TIERS ───────────────────────────────── */}
        {view === "models" && (
          <>
            <section className="grid">
              {/* Per-tier model cards */}
              {(() => {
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
                return Object.values(m).map((t) => (
                  <Card key={t.tier}>
                    <span className="model-name-tag">{t.tier}</span>
                    <div className="tier-model-name">{t.model}</div>
                    <div className="mstat"><span>Target</span>
                      <b><span className={"tag " + t.target}>{t.target}</span></b></div>
                    <div className="mstat"><span>Calls</span><b>{t.calls}</b></div>
                    <div className="mstat"><span>p50 / p95 latency</span>
                      <b>{fmtMs(p50(t.lat))} / {fmtMs(p95(t.lat))}</b></div>
                    <div className="mstat"><span>TTFB p50</span>
                      <b>{t.ttfb.length ? p50(t.ttfb) + " ms" : "—"}</b></div>
                    <div className="mstat"><span>Error rate</span>
                      <b style={{ color: t.errors / t.calls > 0.05 ? C.red : C.green }}>
                        {pct(t.errors, t.calls)}%
                      </b></div>
                    <div className="mstat"><span>Tokens (in / out)</span>
                      <b>{t.promptTok.toLocaleString()} / {t.compTok.toLocaleString()}</b></div>
                    <div className="mstat"><span>Tokens estimated</span>
                      <b>{t.estimated}</b></div>
                    <div className="mstat"><span>Spent USD (measured)</span>
                      <b>{fmtUsd(sumSpent(t.rows), 5)}</b></div>
                    <div className="mstat"><span>Saved USD (estimate)</span>
                      <b>{fmtUsd(sumSaved(t.rows), 5)}</b></div>
                  </Card>
                ));
              })()}
            </section>

            {/* Routing reasons breakdown table */}
            <Card title="Routing reasons breakdown" style={{ marginTop: 14 }}>
              <div className="tw">
                <table>
                  <thead><tr>
                    <th>Reason</th><th>Description</th><th>Count</th><th>Share</th>
                  </tr></thead>
                  <tbody>
                    {reasonCounts.map((r) => (
                      <tr key={r.reason}>
                        <td><span className="reason-tag" style={{ background: r.color + "22", color: r.color, border: `1px solid ${r.color}44` }}>{r.reason}</span></td>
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
        )}

        {/* ── SETTINGS ─────────────────────────────────────── */}
        {view === "settings" && (
          <div className="grid">
            <Card title="Connection">
              <p className="empty left" style={{ color: "#6b7280", fontSize: 14, lineHeight: 1.8 }}>
                The dashboard reads <code>/api/requests</code> from your router through the
                Vite proxy. Point it at the router, and pass the key if the router has one:
              </p>
              <div className="code-block">{`# macOS, Linux, Git Bash
ROUTER_URL=http://localhost:8080 ROUTER_API_KEY=... npm run dev

# PowerShell
$env:ROUTER_URL = "http://localhost:8080"; $env:ROUTER_API_KEY = "..."; npm run dev`}</div>
              <div style={{ marginTop: 20 }}>
                <div className="mstat"><span>Backend</span>
                  <b style={{ color: live ? C.green : C.amber }}>{live ? "Connected" : err ? "Error" : everLive.current ? "Unreachable" : "Demo mode"}</b></div>
                <div className="mstat"><span>Feed</span>
                  <b>{paused ? "Paused ⏸" : "Live ▶"}</b></div>
                <div className="mstat"><span>Poll interval</span><b>2.5 s</b></div>
                <div className="mstat"><span>Dashboard version</span><b>0.1.0</b></div>
              </div>
            </Card>

            <Card title="Log schema v1 fields">
              <p className="empty left" style={{ color: "#6b7280", fontSize: 13, lineHeight: 1.8, marginBottom: 12 }}>
                Every row in <code>slm-router.jsonl</code> contains these fields,
                matching <code>SPEC.md</code> log schema v1:
              </p>
              {[
                ["v",                 "Schema version (always 1)"],
                ["ts",                "Unix time in milliseconds"],
                ["request_id",        "Unique request identifier"],
                ["session_id",        "Session for pinning"],
                ["session_source",    "header or fingerprint"],
                ["policy",            "auto | local-only | cloud-only"],
                ["target",            "local or cloud"],
                ["tier",              "Tier name (e.g. small, mid, top)"],
                ["reason",            "Routing rule that fired"],
                ["failed_over",       "true if failover occurred"],
                ["pinned",            "true if session pin applied"],
                ["stream",            "Streamed response?"],
                ["outcome",           "ok | upstream_error | client_disconnect | stream_error"],
                ["ttfb_ms",           "Time to first byte"],
                ["total_ms",          "Total latency"],
                ["prompt_tokens",     "Input token count"],
                ["completion_tokens", "Output token count"],
                ["tokens_estimated",  "true if count is estimated"],
                ["saved_usd",         "Estimate: local tokens at the top tier's price"],
                ["spent_usd",         "Measured: a cloud row's own tokens at its tier's price"],
                ["classifier_score",  "Rule 5 ML score (null if not run)"],
              ].map(([field, desc]) => (
                <div className="mstat" key={field}>
                  <span><code>{field}</code></span>
                  <b style={{ fontSize: 12, color: "#6b7280", fontWeight: 500, textAlign: "right", maxWidth: "60%" }}>{desc}</b>
                </div>
              ))}
            </Card>

            <Card title="Routing rules (ordered)">
              {[
                ["1. Forced",      "forced",      "Client sets model to slm-router/local, /cloud, or tier name"],
                ["2. Policy",      "policy",      "Config policy forces a tier (local-only or cloud-only)"],
                ["3. Stateful",    "stateful",    "/v1/responses with store/previous_response_id → cloud"],
                ["4. Pinned",      "pinned",      "Session already pinned to a tier (pins only move up)"],
                ["5. Capability",  "capability",  "Tools, images, or JSON-schema → a tier that supports them (supports_tools, supports_vision)"],
                ["6. Context",     "context",     "Prompt exceeds a tier's max_context_tokens → next tier up"],
                ["7. Complexity",  "complexity",  "Keyword cues hit complexity_threshold"],
                ["8. Classifier",  "classifier",  "Rule 5 ML score ≥ classifier_threshold (default 0.78)"],
                ["9. Default",     "default",     "No rule fired → cheapest allowed tier (local)"],
              ].map(([rule, key, desc]) => (
                <div className="mstat" key={key}>
                  <span>
                    <span className="reason-tag" style={{
                      background: (REASON_META[key]?.color ?? "#64748b") + "22",
                      color: REASON_META[key]?.color ?? "#64748b",
                      border: `1px solid ${(REASON_META[key]?.color ?? "#64748b")}44`,
                    }}>{rule}</span>
                  </span>
                  <b style={{ fontSize: 12, color: "#6b7280", fontWeight: 500, textAlign: "right", maxWidth: "65%" }}>{desc}</b>
                </div>
              ))}
            </Card>
          </div>
        )}
      </main>

      {/* ── Detail drawer ────────────────────────────────────── */}
      {sel && (
        <div className="scrim" onClick={() => setSel(null)}>
          <aside className="drawer" onClick={(e) => e.stopPropagation()}>
            <button className="x" onClick={() => setSel(null)} aria-label="Close">×</button>
            <h2>{sel.id}</h2>
            <p className="prompt">{sel.prompt}</p>

            <div style={{ display: "flex", gap: 8, marginBottom: 16, flexWrap: "wrap" }}>
              <span className={"tag " + sel.target}>{sel.target}</span>
              {sel.failed_over && <span className="badge-warn">failover</span>}
              {sel.pinned      && <span className="badge-info">pinned</span>}
              {sel.tokens_estimated && <span className="badge-warn">estimated</span>}
              {sel.stream      && <span className="badge-info">stream</span>}
            </div>

            {[
              ["Tier",             sel.tier],
              ["Model",            sel.model],
              ["Reason",           sel.reason],
              ["Policy",           sel.policy],
              ["Session",          sel.session_id],
              ["Session source",   sel.session_source],
              ["TTFB",             sel.ttfb_ms ? sel.ttfb_ms + " ms" : "—"],
              ["Total latency",    sel.total_ms + " ms"],
              ["Prompt tokens",    sel.prompt_tokens ?? "—"],
              ["Completion tokens",sel.completion_tokens ?? "—"],
              ["Tokens estimated", sel.tokens_estimated ? "yes ⚠" : "no (exact)"],
              ["Classifier score", sel.classifier_score != null ? sel.classifier_score : "— (not run)"],
              ["Spent USD",        sel.spent_usd != null ? "$" + sel.spent_usd.toFixed(6) : "—"],
              ["Saved USD",        sel.saved_usd != null ? "$" + sel.saved_usd.toFixed(6) : "—"],
              ["Outcome",          sel.outcome],
              ["HTTP status",      sel.status],
              ["Time",             fmtTime(sel.ts)],
            ].map(([k, v]) => (
              <div className="kv" key={k}>
                <span>{k}</span>
                <b style={
                  k === "Outcome" && v !== "ok" ? { color: C.red } :
                  k === "Outcome" ? { color: C.green } : {}
                }>{String(v)}</b>
              </div>
            ))}
          </aside>
        </div>
      )}
    </div>
  );
}

// ── Sub-components ────────────────────────────────────────────────────────────
const Kpi = ({ label, value, hero, small, accent }) => (
  <div className={["kpi", hero ? "hero" : "", small ? "small" : "", accent ? `accent-${accent}` : ""].filter(Boolean).join(" ")}>
    <span>{label}</span>
    <b className="kpi-val">{value}</b>
  </div>
);

const Card = ({ title, wide, children, style }) => (
  <div className={"card" + (wide ? " wide" : "")} style={style}>
    {title && <h3>{title}</h3>}
    {children}
  </div>
);

// Full table shows reason + tier; compact shows fewer columns
const Table = ({ rows, onPick, full }) => (
  <div className="tw">
    <table>
      <thead>
        <tr>
          <th>Time</th>
          <th>Prompt</th>
          <th>Target</th>
          <th>Tier</th>
          <th>Reason</th>
          {full && <th>TTFB</th>}
          <th>Total</th>
          <th>Outcome</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.id} onClick={() => onPick(r)} tabIndex={0}
            onKeyDown={(e) => e.key === "Enter" && onPick(r)}>
            <td>{fmtTime(r.ts)}</td>
            <td className="p">{r.prompt}</td>
            <td><span className={"tag " + r.target}>{r.target}</span></td>
            <td><span className="tier-badge">{r.tier}</span></td>
            <td>
              <span className="reason-tag" style={{
                background: (REASON_META[r.reason]?.color ?? "#64748b") + "18",
                color: REASON_META[r.reason]?.color ?? "#64748b",
                border: `1px solid ${(REASON_META[r.reason]?.color ?? "#64748b")}30`,
              }}>
                {r.reason}
                {r.failed_over && " ⚡"}
              </span>
            </td>
            {full && <td style={{ color: C.muted }}>{r.ttfb_ms ? r.ttfb_ms + " ms" : "—"}</td>}
            <td>{r.total_ms} ms</td>
            <td className={r.outcome === "ok" ? "ok" : "error"}>{r.outcome}</td>
          </tr>
        ))}
      </tbody>
    </table>
  </div>
);
