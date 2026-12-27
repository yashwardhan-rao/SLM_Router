// Settings: how the dashboard connects, the log fields, and the routing rules.
import React from "react";
import { C, reasonStyle } from "./format.js";
import { Card } from "./components.jsx";
import version from "./version.js";
import { POLL_MS } from "./useRequests.js";

const FIELDS = [
  ["v",                 "Schema version (2 when answer_check is on, else 1)"],
  ["ts",                "Unix time in milliseconds"],
  ["request_id",        "Unique request identifier"],
  ["session_id",        "Session for pinning"],
  ["session_source",    "header or fingerprint"],
  ["policy",            "auto | local-only | cloud-only"],
  ["target",            "local or cloud"],
  ["tier",              "Tier name (e.g. local, cloud)"],
  ["reason",            "Routing rule that fired"],
  ["failed_over",       "true if failover occurred"],
  ["pinned",            "true if session pin applied"],
  ["stream",            "Streamed response?"],
  ["status",            "HTTP status sent to the client"],
  ["outcome",           "ok | upstream_error | client_disconnect | stream_error"],
  ["ttfb_ms",           "Time to first byte"],
  ["total_ms",          "Total latency"],
  ["prompt_tokens",     "Input token count"],
  ["completion_tokens", "Output token count"],
  ["tokens_estimated",  "true if count is estimated"],
  ["saved_usd",         "Estimate: the row's tokens at the top tier's price, minus this tier's"],
  ["classifier_score",  "Rule 5 ML score (null if not run)"],
  ["check_score",       "Version 2 only: chance the local answer is wrong, by the model's own check (null if not checked)"],
];

// In the order the router applies them: routing::decide, then failover when the tier fails.
const RULES = [
  ["forced",      "Client sets model to slm-router/local, /cloud, or a tier name"],
  ["policy",      "Config or X-Router-Policy allows one tier, or private content (a secret, a private cue) keeps auto local-only"],
  ["stateful",    "/v1/responses with previous_response_id, conversation, store, background or an item_reference → a stateful tier"],
  ["capability",  "Tools, images, or JSON-schema → a tier that supports them (supports_tools, supports_vision)"],
  ["context",     "Prompt exceeds a tier's max_context_tokens → next tier up"],
  ["complexity",  "Rule 5: a long prompt, or reasoning and hint cues reaching complexity_threshold"],
  ["classifier",  "Rule 5: the classifier's score reaches classifier_threshold (default: calibrated into the model)"],
  ["default",     "No rule fired → cheapest allowed tier"],
  ["pinned",      "After the checks, auto only: the session's pin is at or above the tier they chose, so the pin's tier serves (pins only move up)"],
  ["circuit_open",      "At dispatch: the chosen tier's breaker is open → next tier up, failed_over set"],
  ["local_unavailable", "At dispatch: the local tier is unreachable or answered 5xx (or 429, with failover_on_429) → next tier up, failed_over set"],
  ["tier_unavailable",  "At dispatch: a remote tier failed the same way → next tier up, failed_over set"],
];

const note = { fontSize: 12, color: "#6b7280", fontWeight: 500, textAlign: "right" };

export default function SettingsView({ live, err, everLive, paused }) {
  return (
    <div className="grid">
      <Card title="Connection">
        <p className="empty left" style={{ color: "#6b7280", fontSize: 14, lineHeight: 1.8 }}>
          The dashboard reads <code>/api/requests</code> from your router through the
          Vite proxy. Point it at the router, and pass the key if the router has one:
        </p>
        <div className="code-block" style={{ whiteSpace: "pre-wrap" }}>{`# macOS, Linux, Git Bash
ROUTER_URL=http://localhost:8080 ROUTER_API_KEY=... npm run dev

# PowerShell
$env:ROUTER_URL = "http://localhost:8080"; $env:ROUTER_API_KEY = "..."; npm run dev`}</div>
        <div style={{ marginTop: 20 }}>
          <div className="mstat"><span>Backend</span>
            <b style={{ color: live ? C.okText : "#92400e" }}>{live ? "Connected" : err ? "Error" : everLive ? "Unreachable" : "Demo mode"}</b></div>
          <div className="mstat"><span>Feed</span>
            <b>{paused ? "Paused ⏸" : "Live ▶"}</b></div>
          <div className="mstat"><span>Poll interval</span><b>{POLL_MS / 1000} s</b></div>
          <div className="mstat"><span>Dashboard version</span><b>{version}</b></div>
        </div>
      </Card>

      <Card title="Log fields">
        <p className="empty left" style={{ color: "#6b7280", fontSize: 13, lineHeight: 1.8, marginBottom: 12 }}>
          Every row in <code>slm-router.jsonl</code> has these fields, as in
          the <code>SPEC.md</code> log schema (<code>check_score</code> only in version 2). <code>/api/requests</code> adds <code>id</code> (the
          request_id), <code>model</code> and <code>spent_usd</code> (measured: a cloud row's tokens
          at its tier's price in the config).
        </p>
        {FIELDS.map(([field, desc]) => (
          <div className="mstat" key={field}>
            <span style={{ textTransform: "none" }}><code>{field}</code></span>
            <b style={{ ...note, maxWidth: "60%" }}>{desc}</b>
          </div>
        ))}
      </Card>

      <Card title="Routing reasons, in the order applied">
        {RULES.map(([key, desc]) => (
          <div className="mstat" key={key}>
            <span><span className="reason-tag" style={{ ...reasonStyle(key, "22", "44"), textTransform: "none" }}>{key}</span></span>
            <b style={{ ...note, maxWidth: "65%" }}>{desc}</b>
          </div>
        ))}
      </Card>
    </div>
  );
}
