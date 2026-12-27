// The shell: sidebar, header, the four views, and the request drawer.
import React, { useCallback, useMemo, useRef, useState } from "react";
import { BREAKER, REASON_META, backendStatus, isError, p50, p95, sumSaved, sumSpent } from "./format.js";
import { Icons } from "./components.jsx";
import { useRequests } from "./useRequests.js";
import { useHealth } from "./useHealth.js";
import OverviewView from "./OverviewView.jsx";
import RequestsView from "./RequestsView.jsx";
import ModelsView from "./ModelsView.jsx";
import SettingsView from "./SettingsView.jsx";
import Drawer from "./Drawer.jsx";
import { DemoBanner, EmptyLog, ErrorPanel } from "./Notices.jsx";
import version from "./version.js";
import "./styles.css";

const NAV = [
  ["overview", "Overview",  Icons.overview],
  ["requests", "Requests",  Icons.requests],
  ["models",   "Models",    Icons.models],
  ["settings", "Settings",  Icons.settings],
];

export default function App() {
  const [paused, setPaused] = useState(false);
  const [view, setView]     = useState("overview");
  const [q, setQ]           = useState("");
  const [tierFilter, setTierFilter] = useState("all");
  const [sel, setSel]       = useState(null);
  const opener = useRef(null);
  const pick = (r, el) => { opener.current = el; setSel(r); };
  const close = useCallback(() => setSel(null), []);
  const { rows, live, err, status, down, everLive } = useRequests(paused);
  const health = useHealth(paused);
  const [backend, dotKind] = backendStatus({ paused, live, err, everLive, hasRows: rows.length > 0 });
  const demo = !everLive && rows.length > 0;
  const stale = everLive && !live && !err; // router gone: the figures are the last read
  // What the figures cover: /api/requests serves the newest 500 log rows, `stats` reads them all.
  const scope = err && !rows.length ? "No requests to show: the router answered with an error"
    : everLive ? `The newest ${rows.length} request${rows.length === 1 ? "" : "s"} in the router's log`
      + (rows.length >= 500 ? " (all the dashboard reads; slm-router stats covers the whole log)" : "")
      + (live ? "" : ", as last read")
    : rows.length ? "Demo data: no router has answered yet" : "Connecting to the router…";
  const go = (k) => { setView(k); window.scrollTo(0, 0); };

  // ── Derived stats (matches `slm-router stats` over the same rows) ───────────
  const stats = useMemo(() => {
    const n          = rows.length;
    const local      = rows.filter((r) => r.target === "local").length;
    const localLat   = rows.filter((r) => r.target === "local").map((r) => r.total_ms);
    const cloudLat   = rows.filter((r) => r.target === "cloud").map((r) => r.total_ms);
    return {
      n, local, cloud: n - local,
      failovers:   rows.filter((r) => r.failed_over).length,
      errors:      rows.filter(isError).length,
      disconnects: rows.filter((r) => r.outcome === "client_disconnect").length,
      estimated:   rows.filter((r) => r.tokens_estimated).length,
      tokensLocal: rows
        .filter((r) => r.target === "local")
        .reduce((s, r) => s + (r.prompt_tokens || 0) + (r.completion_tokens || 0), 0),
      savedUsd: sumSaved(rows),
      spentUsd: sumSpent(rows),
      local_p50: p50(localLat), local_p95: p95(localLat),
      cloud_p50: p50(cloudLat), cloud_p95: p95(cloudLat),
    };
  }, [rows]);

  // Routing reasons breakdown, for the Overview donut and the Models table.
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

  return (
    <div className="shell">
      <aside className="side">
        <div className="brand">
          SLM{" "}<br />Router
          <em>dashboard v{version}</em>
          <span className="brand-accent" />
        </div>
        <nav aria-label="Views">
          {NAV.map(([k, label, icon]) => (
            <button key={k} className={view === k ? "on" : ""} aria-current={view === k ? "page" : undefined} onClick={() => go(k)}>
              {icon}{label}
            </button>
          ))}
        </nav>
        <div className="vault">
          <span className={"dot " + dotKind} />
          {backend}
        </div>
      </aside>

      <main>
        <header className="top">
          <div>
            <h1>{NAV.find(([k]) => k === view)[1]}</h1>
            <p>{scope}</p>
            {health && (
              <ul className="health" aria-label="Each tier now" aria-live="polite">
                {health.map((t) => (
                  <li key={t.name} title={`circuit breaker: ${t.circuit}`}>
                    <span className="hdot" style={{ background: BREAKER[t.circuit].color }} />
                    <b>{t.name}</b> {BREAKER[t.circuit].text}
                  </li>
                ))}
              </ul>
            )}
          </div>
          <button className="pill" onClick={() => setPaused((p) => !p)}>
            {paused ? "▶ Resume" : "⏸ Pause"}
          </button>
        </header>

        {demo && <DemoBanner down={down} />}
        {err && view !== "settings" ? <ErrorPanel err={err} status={status} /> : (
          <div className={stale && view !== "settings" ? "stale" : undefined}>
            {view === "overview" && (rows.length || !live ? (
              <OverviewView rows={rows} stats={stats} reasonCounts={reasonCounts} onPick={pick} />
            ) : <EmptyLog />)}
            {view === "requests" && (
              <RequestsView rows={rows} demo={!everLive} onPick={pick}
                q={q} setQ={setQ} tierFilter={tierFilter} setTierFilter={setTierFilter} />
            )}
            {view === "models" && <ModelsView rows={rows} stats={stats} reasonCounts={reasonCounts} />}
            {view === "settings" && (
              <SettingsView live={live} err={err} everLive={everLive} paused={paused} />
            )}
          </div>
        )}
      </main>

      {sel && <Drawer sel={sel} onClose={close} opener={opener} />}
    </div>
  );
}
