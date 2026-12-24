import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// ROUTER_URL points at the running router, e.g. ROUTER_URL=http://localhost:8090 npm run dev.
// ROUTER_API_KEY is sent as the bearer token, for a router started with ROUTER_API_KEY set.
const key = process.env.ROUTER_API_KEY;
const router = {
  target: process.env.ROUTER_URL || "http://localhost:8080",
  headers: key ? { Authorization: `Bearer ${key}` } : {},
  // A bare 500 on ECONNREFUSED says nothing: answer with a JSON body the UI can name the cause from.
  configure: (proxy) => proxy.on("error", (e, _req, res) => {
    if (!res.writeHead || res.headersSent) return;
    res.writeHead(502, { "Content-Type": "application/json" });
    res.end(JSON.stringify({ error: { code: "router_unreachable",
      message: `No router answered at ${router.target} (${e.code || e.message})` } }));
  }),
};

export default defineConfig({
  plugins: [react()],
  server: {
    // /api/requests for the rows, /health for each tier's breaker.
    proxy: { "/api": router, "/health": router },
  },
});
