// Polls the router's GET /health (since 1.4.0) for each tier's circuit breaker, beside useRequests.
// Null when there is no answer to show: no router (demo mode), a router before 1.4.0, an error.
// The header then shows nothing rather than a state the router never reported.
import { useEffect, useState } from "react";
import { POLL_MS } from "./useRequests.js";
import { healthTiers } from "./format.js";

export function useHealth(paused) {
  const [tiers, setTiers] = useState(null);
  useEffect(() => {
    if (paused) return;
    const tick = async () => {
      try {
        const r = await fetch("/health", { signal: AbortSignal.timeout(10_000) });
        setTiers(r.ok ? healthTiers(await r.json()) : null);
      } catch { setTiers(null); }
    };
    tick();
    const timer = setInterval(tick, POLL_MS);
    return () => clearInterval(timer);
  }, [paused]);
  return tiers;
}
