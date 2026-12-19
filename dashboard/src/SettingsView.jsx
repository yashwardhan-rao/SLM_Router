// Settings: how the dashboard connects, the log fields, and the routing rules.
import React from "react";
import { C, reasonStyle } from "./format.js";
import { Card } from "./components.jsx";
import { POLL_MS } from "./useRequests.js";

const FIELDS = [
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
];

const RULES = [
  ["1. Forced",      "forced",      "Client sets model to slm-router/local, /cloud, or tier name"],
  ["2. Policy",      "policy",      "Config or X-Router-Policy allows one tier, or private content (a secret, a private cue) keeps auto local-only"],
  ["3. Stateful",    "stateful",    "/v1/responses with store/previous_response_id → cloud"],
  ["4. Pinned",      "pinned",      "Session already pinned to a tier (pins only move up)"],
  ["5. Capability",  "capability",  "Tools, images, or JSON-schema → a tier that supports them (supports_tools, supports_vision)"],
  ["6. Context",     "context",     "Prompt exceeds a tier's max_context_tokens → next tier up"],
  ["7. Complexity",  "complexity",  "Rule 5: a long prompt, or reasoning and hint cues reaching complexity_threshold"],
  ["8. Classifier",  "classifier",  "Rule 5: the classifier's score reaches classifier_threshold (default: calibrated into the model)"],
  ["9. Default",     "default",     "No rule fired → cheapest allowed tier (local)"],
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
        <div className="code-block">{`# macOS, Linux, Git Bash
ROUTER_URL=http://localhost:8080 ROUTER_API_KEY=... npm run dev

# PowerShell
$env:ROUTER_URL = "http://localhost:8080"; $env:ROUTER_API_KEY = "..."; npm run dev`}</div>
        <div style={{ marginTop: 20 }}>
          <div className="mstat"><span>Backend</span>
            <b style={{ color: live ? C.green : C.amber }}>{live ? "Connected" : err ? "Error" : everLive ? "Unreachable" : "Demo mode"}</b></div>
          <div className="mstat"><span>Feed</span>
            <b>{paused ? "Paused ⏸" : "Live ▶"}</b></div>
          <div className="mstat"><span>Poll interval</span><b>{POLL_MS / 1000} s</b></div>
          <div className="mstat"><span>Dashboard version</span><b>0.1.0</b></div>
        </div>
      </Card>

      <Card title="Log schema v1 fields">
        <p className="empty left" style={{ color: "#6b7280", fontSize: 13, lineHeight: 1.8, marginBottom: 12 }}>
          Every row in <code>slm-router.jsonl</code> contains these fields,
          matching <code>SPEC.md</code> log schema v1:
        </p>
        {FIELDS.map(([field, desc]) => (
          <div className="mstat" key={field}>
            <span><code>{field}</code></span>
            <b style={{ ...note, maxWidth: "60%" }}>{desc}</b>
          </div>
        ))}
      </Card>

      <Card title="Routing rules (ordered)">
        {RULES.map(([rule, key, desc]) => (
          <div className="mstat" key={key}>
            <span><span className="reason-tag" style={reasonStyle(key, "22", "44")}>{rule}</span></span>
            <b style={{ ...note, maxWidth: "65%" }}>{desc}</b>
          </div>
        ))}
      </Card>
    </div>
  );
}
