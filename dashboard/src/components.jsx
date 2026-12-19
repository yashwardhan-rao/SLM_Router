// Small building blocks shared by the views.
import React from "react";
import { C, fmtTime, reasonStyle } from "./format.js";

export const LightTooltip = ({ active, payload, label }) => {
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

export const Icons = {
  overview: <svg className="nav-icon" viewBox="0 0 20 20" fill="currentColor"><rect x="2" y="2" width="7" height="7" rx="1.5"/><rect x="11" y="2" width="7" height="7" rx="1.5"/><rect x="2" y="11" width="7" height="7" rx="1.5"/><rect x="11" y="11" width="7" height="7" rx="1.5"/></svg>,
  requests: <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M4 6h12M4 10h8M4 14h10"/></svg>,
  models:   <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="10" cy="4.5" r="1.8" fill="currentColor" stroke="none"/><circle cx="4.5" cy="14.5" r="1.8" fill="currentColor" stroke="none"/><circle cx="15.5" cy="14.5" r="1.8" fill="currentColor" stroke="none"/><path d="M10 6.3v4.2M8.6 10.5l-2.6 2.5M11.4 10.5l2.6 2.5"/></svg>,
  settings: <svg className="nav-icon" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="10" cy="10" r="2.5"/><path d="M10 2v2M10 16v2M2 10h2M16 10h2M4.2 4.2l1.4 1.4M14.4 14.4l1.4 1.4M4.2 15.8l1.4-1.4M14.4 5.6l1.4-1.4"/></svg>,
};

export const Kpi = ({ label, value, hero, small, accent }) => (
  <div className={["kpi", hero ? "hero" : "", small ? "small" : "", accent ? `accent-${accent}` : ""].filter(Boolean).join(" ")}>
    <span>{label}</span>
    <b className="kpi-val">{value}</b>
  </div>
);

export const Card = ({ title, wide, children, style }) => (
  <div className={"card" + (wide ? " wide" : "")} style={style}>
    {title && <h3>{title}</h3>}
    {children}
  </div>
);

// Full table shows reason + tier; compact shows fewer columns
export const Table = ({ rows, onPick, full }) => (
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
              <span className="reason-tag" style={reasonStyle(r.reason, "18", "30")}>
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
