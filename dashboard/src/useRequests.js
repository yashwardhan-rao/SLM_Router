// Polls the router's /api/requests every 2.5 s, with demo rows while no router has ever answered.
import { useEffect, useRef, useState } from "react";
import { demoRequests, makeRequest, fetchRequests } from "./api.js";

export const POLL_MS = 2500;

export function useRequests(paused) {
  // Empty until the first poll answers, so a live router's rows never follow a flash of demo rows.
  const [rows, setRows] = useState([]);
  const [live, setLive] = useState(false);
  const [err, setErr]   = useState(null);
  const [status, setStatus] = useState(null);
  const [down, setDown] = useState(null);
  // Set once the router has answered: from then on demo rows are never mixed into real ones.
  const everLive = useRef(false);

  useEffect(() => {
    if (paused) return;
    const tick = async () => {
      const r = await fetchRequests();
      setLive(r.live);
      setErr(r.error);
      setStatus(r.status ?? null);
      setDown(r.down);
      if (r.live) {
        everLive.current = true;
        setRows(r.data);
      } else if (r.error) {
        // The router answered with an error (a wrong key, an unreadable log): show it, never demo rows.
        if (!everLive.current) setRows([]);
        everLive.current = true;
      } else if (!everLive.current) {
        setRows((p) => (p.length ? [makeRequest(), ...p].slice(0, 300) : demoRequests(80)));
      }
    };
    tick();
    const timer = setInterval(tick, POLL_MS);
    return () => clearInterval(timer);
  }, [paused]);

  return { rows, live, err, status, down, everLive: everLive.current };
}
