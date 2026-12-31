// The detail panel for one request. Closes on the ×, a click outside it, or Escape.
import React, { useEffect, useRef } from "react";
import { C, fmtMs, fmtTime } from "./format.js";

const FOCUSABLE = 'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';

// `opener` is a ref to the row that opened it: focus goes back there on close.
export default function Drawer({ sel, onClose, opener }) {
  const box = useRef(null);
  useEffect(() => {
    box.current.focus();
    return () => opener?.current?.isConnected && opener.current.focus();
  }, [opener]);
  // Tab cycles inside the dialog.
  const trap = (e) => {
    if (e.key !== "Tab") return;
    const f = [...box.current.querySelectorAll(FOCUSABLE)];
    const [first, last] = [f[0], f[f.length - 1]];
    if (e.shiftKey && (document.activeElement === first || document.activeElement === box.current)) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };
  useEffect(() => {
    const onKey = (e) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="scrim" onClick={onClose}>
      <aside className="drawer" ref={box} tabIndex={-1} role="dialog" aria-modal="true"
        aria-labelledby="drawer-title" onKeyDown={trap} onClick={(e) => e.stopPropagation()}>
        <button className="x" onClick={onClose} aria-label="Close">×</button>
        <h2 id="drawer-title">{sel.id}</h2>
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
          ["Model",            sel.model ?? "— (tier not in the config)"],
          ["Reason",           sel.reason],
          ["Policy",           sel.policy],
          ["Session",          sel.session_id],
          ["Session source",   sel.session_source],
          ["TTFB",             sel.ttfb_ms ? fmtMs(sel.ttfb_ms) : "—"],
          ["Total latency",    fmtMs(sel.total_ms)],
          ["Prompt tokens",    sel.prompt_tokens ?? "—"],
          ["Completion tokens",sel.completion_tokens ?? "—"],
          ["Tokens estimated", sel.tokens_estimated ? "yes ⚠" : "no (exact)"],
          ["Classifier score", sel.classifier_score != null ? sel.classifier_score : "— (not run)"],
          ["Spent USD",        sel.spent_usd != null ? "$" + sel.spent_usd.toFixed(6) : "—"],
          ["Saved USD",        sel.saved_usd != null ? "$" + sel.saved_usd.toFixed(6) : "—"],
          // Only rows logged while the answer check is on carry these.
          ...(sel.check_score != null ? [["Check score", sel.check_score]] : []),
          ...(sel.escalation ? [["Escalation", sel.escalation]] : []),
          ...(sel.discarded_tier ? [["Discarded answer", `${sel.discarded_tier}: ${sel.discarded_prompt_tokens} in, ${sel.discarded_completion_tokens} out`]] : []),
          ["Outcome",          sel.outcome],
          ["HTTP status",      sel.status],
          ["Time",             fmtTime(sel.ts)],
        ].map(([k, v]) => (
          <div className="kv" key={k}>
            <span>{k}</span>
            <b style={
              k === "Outcome" && v !== "ok" ? { color: C.red } :
              k === "Outcome" ? { color: C.okText } : {}
            }>{String(v)}</b>
          </div>
        ))}
      </aside>
    </div>
  );
}
