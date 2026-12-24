// The banners and panels that say why the figures are not a live router's.
import React from "react";

// Shown over demo rows, so they are never taken for the router's own.
export const DemoBanner = ({ down }) => (
  <div className="notice" role="status">
    <b>Demo data: this is not your router</b>
    The router at the proxied URL did not answer{down ? ` (${down})` : ""}, so these are invented requests.
    Start the router, or set <code>ROUTER_URL</code> when running <code>npm run dev</code>.
  </div>
);

// Replaces the KPIs and charts when the router answered with an error. A 401 means the key is missing.
export const ErrorPanel = ({ err, status }) => (
  <div className="notice err" role="alert">
    <b>The router answered with an error</b>
    {err}
    {status === 401 && (
      <p>Restart the dashboard with <code>ROUTER_API_KEY=&lt;key&gt; npm run dev</code>.</p>
    )}
  </div>
);

export const EmptyLog = () => (
  <p className="empty">No requests yet. Send one to your router's <code>/v1/chat/completions</code>.</p>
);
