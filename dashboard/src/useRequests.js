// Polls the router's /api/requests every 2.5 s, with demo rows until the router first answers.
import { useEffect, useRef, useState } from "react";
import { demoRequests, makeRequest, fetchRequests } from "./api.js";

export const POLL_MS = 2500;

export function useRequests(paused) {
  const [rows, setRows] = useState(() => demoRequests(80));
  const [live, setLive] = useState(false);
  const [err, setErr]   = useState(null);
  // Set once the router has answered: from then on demo rows are never mixed into real ones.
  const everLive = useRef(false);

  useEffect(() => {
    if (paused) return;
    const tick = async () => {
      const r = await fetchRequests();
      setLive(r.live);
      setErr(r.error);
      if (r.live) {
        everLive.current = true;
        setRows(r.data);
      } else if (r.error) {
        // The router answered with an error (a wrong key, an unreadable log): show it, never demo rows.
        if (!everLive.current) setRows([]);
        everLive.current = true;
      } else if (!everLive.current) {
        setRows((p) => [makeRequest(), ...p].slice(0, 300));
      }
    };
    tick();
    const timer = setInterval(tick, POLL_MS);
    return () => clearInterval(timer);
  }, [paused]);

  return { rows, live, err, everLive: everLive.current };
}
