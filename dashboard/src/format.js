// Colours, reason labels, and the number helpers every view shares.

export const C = {
  lime:    "#b5f23d",
  black:   "#0a0a0a",
  green:   "#22c55e",
  okText:  "#15803d", // green dark enough to read as text on white
  red:     "#dc2626",
  amber:   "#f59e0b",
  sky:     "#38bdf8",
  purple:  "#a78bfa",
  muted:   "#4b5563",
  grid:    "rgba(0,0,0,0.05)",
};

// Reason → human label + color
export const REASON_META = {
  default:          { label: "Default",           color: C.lime   },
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
  answer_check:     { label: "Weak answer → higher tier", color: C.purple },
};

const reasonColor = (reason) => REASON_META[reason]?.color ?? "#64748b";

// The tinted pill a reason is shown in; `bg` and `border` are hex alpha suffixes. The text stays
// dark: the tint carries the identity, and pale hues such as lime are unreadable as text.
export const reasonStyle = (reason, bg, border) => ({
  background: reasonColor(reason) + bg,
  color: "#1f2937",
  border: `1px solid ${reasonColor(reason)}${border}`,
});

export const fmtMs  = (ms) => ms == null ? "n/a" : ms >= 1000 ? (ms / 1000).toFixed(1) + " s" : ms + " ms";
// The time of day, with the date in front when it is not today, so rows from two days stay apart.
export const fmtTime = (t, now = Date.now()) => {
  const d = new Date(t);
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  const today = d.toDateString() === new Date(now).toDateString();
  return today ? time : d.toLocaleDateString([], { month: "short", day: "numeric" }) + ", " + time;
};
// Money without float noise (0.0000032999999999999997 -> 0.0000033), keeping 12 significant digits.
export const cleanNum = (x) => (typeof x === "number" ? Number(x.toPrecision(12)) : x);
// The sidebar's status: its words, and the dot's kind (live, demo, or paused/neutral).
export const backendStatus = ({ paused, live, err, everLive, hasRows }) =>
  paused ? ["Paused", "paused"]
    : live ? ["Live backend", "live"]
    : err ? [`Router error: ${err}`, "demo"]
    : everLive ? ["Router unreachable", "demo"]
    : hasRows ? ["Demo data", "demo"] : ["Connecting…", "demo"];
// One decimal, as `slm-router stats` prints "routed local".
export const pct = (a, b) => (b ? Math.round((a / b) * 1000) / 10 : 0);
// Nearest-rank, as `slm-router stats` computes it; null (shown "n/a") when there is nothing to rank.
const percentile = (arr, p) => {
  if (!arr.length) return null;
  const s = [...arr].sort((a, b) => a - b);
  return s[Math.max(1, Math.ceil(p * s.length)) - 1];
};
export const p50 = (arr) => percentile(arr, 0.5);
export const p95 = (arr) => percentile(arr, 0.95);
// `slm-router stats` counts a client disconnect apart from errors.
// A fixed tier order, local tiers first, then by name, so cards, bars and filters do not swap
// places each time the newest request comes from another tier.
export const byTier = (a, b) =>
  (a.target === "local" ? 0 : 1) - (b.target === "local" ? 0 : 1) || a.tier.localeCompare(b.tier);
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
// Six decimals everywhere, as `stats` prints them: one local answer saves about $0.000005.
export const fmtUsd = (v) => (v == null ? "n/a" : "$" + v.toFixed(6));

// RFC 4180: a cell holding a comma, quote or newline is quoted, its quotes doubled.
const csvCell = (v) => {
  const s = v == null ? "" : String(v);
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
};
export const toCsv = (head, rows) => [head, ...rows].map((r) => r.map(csvCell).join(",")).join("\n");

const MIN = 60000;
const STEPS = [
  [MIN, "minute"], [5 * MIN, "5 minutes"], [15 * MIN, "15 minutes"],
  [60 * MIN, "hour"], [360 * MIN, "6 hours"], [1440 * MIN, "day"],
];
// Requests per bucket, every bucket from the oldest row to the newest, empty ones included, so
// the x-axis is real time. The bucket is the smallest step that keeps it to `max` buckets.
// Buckets start on local clock boundaries (local midnight for days).
export function bucketSeries(rows, max = 48) {
  if (!rows.length) return { unit: "minute", points: [] };
  const ts = rows.map((r) => r.ts);
  const [lo, hi] = [Math.min(...ts), Math.max(...ts)];
  // shortcut: one UTC offset for the whole span, so a DST change shifts buckets an hour that day.
  const off = -new Date(hi).getTimezoneOffset() * MIN;
  const key = (t, s) => Math.floor((t + off) / s);
  const [step, unit] = STEPS.find(([s]) => key(hi, s) - key(lo, s) < max) ?? STEPS[STEPS.length - 1];
  const [k0, k1] = [key(lo, step), key(hi, step)];
  const days = new Date(lo).toDateString() !== new Date(hi).toDateString();
  const label = (k) => {
    const d = new Date(k * step - off);
    const date = d.toLocaleDateString([], { month: "short", day: "numeric" });
    if (step >= 1440 * MIN) return date;
    const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    return days ? `${date}, ${time}` : time;
  };
  const points = Array.from({ length: k1 - k0 + 1 }, (_, i) => ({ t: label(k0 + i), local: 0, cloud: 0 }));
  rows.forEach((r) => { points[key(r.ts, step) - k0][r.target === "local" ? "local" : "cloud"]++; });
  return { unit, points };
}

// What each breaker state means for requests, in words; the raw state goes in the tooltip.
export const BREAKER = {
  // Closed says only that the breaker lets requests through: /health never contacts a tier.
  closed:    { text: "not skipped",              color: "#16a34a" },
  half_open: { text: "one request tries it again", color: "#d97706" },
  open:      { text: "skipped: breaker open",    color: "#dc2626" },
};

// The tiers when the body is /health's shape, else null: without a proxy entry, Vite answers
// /health with the app's own index.html.
export const healthTiers = (body) =>
  Array.isArray(body?.tiers) && body.tiers.every((t) => typeof t?.name === "string" && BREAKER[t.circuit])
    ? body.tiers : null;
