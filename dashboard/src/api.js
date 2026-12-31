// SLM Router Dashboard — API layer
// Reads the router's GET /api/requests (newest request-log rows) and computes the charts from them.
// Falls back to realistic demo data matching the SPEC.md log schema v1.
//
// Log schema v1 fields (from SPEC.md):
//   v, ts, request_id, session_id, session_source, policy, target, tier,
//   reason, failed_over, pinned, stream, status, outcome,
//   ttfb_ms, total_ms, prompt_tokens, completion_tokens, tokens_estimated,
//   saved_usd, classifier_score
//
// Version 2 adds check_score; version 3 (answer_check = "escalate") also escalation,
// discarded_tier, discarded_prompt_tokens, discarded_completion_tokens.
//
// Routing reasons (from SPEC.md):
//   forced, policy, stateful, pinned, capability, context,
//   complexity, classifier, default,
//   local_unavailable, tier_unavailable, circuit_open, answer_check (version 3)
//
// Outcomes: ok, upstream_error, client_disconnect, stream_error

// ── Demo data config ─────────────────────────────────────────────────────────
// `price`: USD per million tokens, in and out.
const TIERS = [
  { name: "small", model: "llama3.2:1b",           local: true,  price: [0, 0] },
  { name: "mid",   model: "openai/gpt-oss-120b",   local: false, price: [0.33, 0.71] },
  { name: "top",   model: "gpt-6.2-sol",            local: false, price: [2, 10] },
];

// Reasons and their weights for realistic demo distribution
const REASON_WEIGHTS = [
  ["default",         0.42],  // cheapest tier, no special rule fired
  ["classifier",      0.18],  // Rule 5 ML classifier sent to cloud
  ["pinned",          0.14],  // session already pinned
  ["complexity",      0.10],  // keyword cues matched
  ["context",         0.06],  // prompt too long for local context
  ["capability",      0.05],  // tools/images → cloud
  ["forced",          0.03],  // client forced a tier
  ["circuit_open",    0.02],  // local circuit breaker open
];

const PROMPTS = [
  "What is the capital of France?",
  "Summarise this support ticket for me",
  "Write a SQL query for monthly revenue by region",
  "Translate this paragraph to Hindi",
  "Explain the Rust borrow checker in simple terms",
  "Classify the sentiment of this customer review",
  "Draft a polite follow-up email to a prospect",
  "Debug this Rust lifetime error: cannot borrow as mutable",
  "Plan a 3-step migration from monolith to microservices",
  "Compare the two vendor contracts and highlight risks",
  "Prove that the square root of 2 is irrational",
  "Write a recursive Fibonacci in Haskell with memoisation",
  "Explain CUDA warp divergence and its effect on throughput",
  "What is the boiling point of water at 8000m altitude?",
  "Implement a lock-free MPSC queue in Rust",
];

const OUTCOMES = [["ok", 0.94], ["upstream_error", 0.03], ["client_disconnect", 0.02], ["stream_error", 0.01]];
const POLICIES = ["auto", "auto", "auto", "auto", "local-only"];

const rnd  = (a, b) => Math.random() * (b - a) + a;
const pick = (weights) => {
  const r = Math.random();
  let acc = 0;
  for (const [val, w] of weights) { acc += w; if (r < acc) return val; }
  return weights[weights.length - 1][0];
};

// ── Single request generator ──────────────────────────────────────────────────
export function makeRequest(i = Date.now()) {
  const reason = pick(REASON_WEIGHTS);
  // Determine tier from reason
  let tierIdx;
  if (reason === "default" || reason === "pinned") {
    tierIdx = 0;  // local small
  } else if (reason === "circuit_open") {
    tierIdx = 1;  // failed over to mid
  } else {
    tierIdx = Math.random() < 0.7 ? 1 : 2;  // cloud (mid or top)
  }
  const tier    = TIERS[tierIdx];
  const isLocal = tier.local;
  const failed  = reason === "circuit_open" || reason === "local_unavailable";

  const promptTokens = Math.round(isLocal ? rnd(40, 420) : rnd(200, 2200));
  const compTokens   = Math.round(isLocal ? rnd(30, 280)  : rnd(100, 400));
  const ttfb         = Math.round(isLocal ? rnd(40, 180)  : rnd(300, 900));
  const total        = Math.round(isLocal ? rnd(80, 520)  : rnd(700, 2800));
  const outcome      = pick(OUTCOMES);
  const estimated    = isLocal && Math.random() < 0.08;

  // As the router prices them: saved_usd is the top tier's cost minus the serving tier's.
  const costAt   = (t) => +((promptTokens * t.price[0] + compTokens * t.price[1]) / 1e6).toFixed(6);
  const savedUsd = +(costAt(TIERS[TIERS.length - 1]) - costAt(tier)).toFixed(6);

  return {
    // Log schema v1 fields
    id:              `req_${i.toString(36).slice(-6)}${Math.floor(rnd(100, 999))}`,
    ts:              Date.now(),
    session_id:      `sess_${Math.floor(rnd(1000, 9999))}`,
    session_source:  Math.random() < 0.6 ? "header" : "fingerprint",
    policy:          pick(POLICIES.map((p) => [p, 1 / POLICIES.length])),
    target:          isLocal ? "local" : "cloud",
    tier:            tier.name,
    model:           tier.model,
    reason,
    failed_over:     failed,
    pinned:          reason === "pinned",
    stream:          Math.random() < 0.55,
    status:          outcome === "ok" ? 200 : outcome === "upstream_error" ? 500 : 200,
    outcome,
    ttfb_ms:         ttfb,
    total_ms:        total,
    // Legacy compat fields (dashboard uses these)
    latency:         total,
    prompt_tokens:   promptTokens,
    completion_tokens: compTokens,
    tokens:          promptTokens + compTokens,
    tokens_estimated: estimated,
    cost:            costAt(tier),
    saved_usd:       savedUsd,
    spent_usd:       isLocal ? null : costAt(tier),
    classifier_score: (reason === "classifier" || reason === "default")
      ? +(rnd(0.1, 0.99)).toFixed(3)
      : null,
    prompt:          PROMPTS[Math.floor(rnd(0, PROMPTS.length))],
    // Derived for charts
    route:           isLocal ? "SLM" : "LLM",   // legacy compat
  };
}

export function demoRequests(n = 60) {
  return Array.from({ length: n }, (_, i) => ({
    ...makeRequest(i + 1),
    ts: Date.now() - i * 42000,
  }));
}

// ── HTTP helpers ──────────────────────────────────────────────────────────────
async function get(path) {
  // A router that accepts the connection but never answers must read as down, not as live.
  const r = await fetch(path, { signal: AbortSignal.timeout(10_000) });
  if (!r.ok) {
    // The router's own errors carry an OpenAI-style body; a dev proxy that cannot reach it sends none.
    const body = await r.json().catch(() => null);
    const proxyDown = body?.error?.code === "router_unreachable";
    throw Object.assign(new Error(`${path} ${r.status}`),
      { status: r.status, routerError: proxyDown ? null : body?.error?.message, down: proxyDown ? body.error.message : null });
  }
  return r.json();
}

export async function fetchRequests() {
  // The log holds metadata only: live rows have no prompt text (prompts_path is a separate file).
  try {
    return { data: await get("/api/requests"), live: true };
  }
  catch (e) { return { data: null, live: false, error: e.routerError || (e.status && !e.down ? `The router answered HTTP ${e.status}` : null), status: e.status, down: e.down || null }; }
}
