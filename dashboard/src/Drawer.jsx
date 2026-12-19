// The detail panel for one request. Closes on the ×, a click outside it, or Escape.
import React, { useEffect } from "react";
import { C, fmtTime } from "./format.js";

export default function Drawer({ sel, onClose }) {
  useEffect(() => {
    const onKey = (e) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="scrim" onClick={onClose}>
      <aside className="drawer" onClick={(e) => e.stopPropagation()}>
        <button className="x" onClick={onClose} aria-label="Close">×</button>
        <h2>{sel.id}</h2>
        {sel.prompt && <p className="prompt">{sel.prompt}</p>}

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
  );
}
