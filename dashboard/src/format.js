// Colours, reason labels, and the number helpers every view shares.

export const C = {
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
export const REASON_META = {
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

const reasonColor = (reason) => REASON_META[reason]?.color ?? "#64748b";

// The tinted pill a reason is shown in; `bg` and `border` are hex alpha suffixes.
export const reasonStyle = (reason, bg, border) => ({
  background: reasonColor(reason) + bg,
  color: reasonColor(reason),
  border: `1px solid ${reasonColor(reason)}${border}`,
});

export const fmtMs  = (ms) => ms == null ? "n/a" : ms >= 1000 ? (ms / 1000).toFixed(1) + " s" : ms + " ms";
export const fmtTime = (t) =>
  new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
export const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);
// Nearest-rank, as `slm-router stats` computes it; null (shown "n/a") when there is nothing to rank.
const percentile = (arr, p) => {
  if (!arr.length) return null;
  const s = [...arr].sort((a, b) => a - b);
  return s[Math.max(1, Math.ceil(p * s.length)) - 1];
};
export const p50 = (arr) => percentile(arr, 0.5);
export const p95 = (arr) => percentile(arr, 0.95);
// `slm-router stats` counts a client disconnect apart from errors.
export const isError = (r) => r.outcome !== "ok" && r.outcome !== "client_disconnect";
// Null when no row carries a price-based saving (no cloud prices configured), as stats shows it.
export const sumSaved = (rs) => {
  const v = rs.map((r) => r.saved_usd).filter((x) => typeof x === "number");
  return v.length ? v.reduce((a, b) => a + b, 0) : null;
};
// Measured: each cloud row's own tokens at its tier's price, as /api/requests and stats price them.
export const sumSpent = (rs) => {
  const v = rs.map((r) => r.spent_usd).filter((x) => typeof x === "number");
  return v.length ? v.reduce((a, b) => a + b, 0) : null;
};
export const fmtUsd = (v, d) => (v == null ? "n/a" : "$" + v.toFixed(d));
