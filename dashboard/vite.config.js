import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// ROUTER_URL points at the running router, e.g. ROUTER_URL=http://localhost:8090 npm run dev.
export default defineConfig({
  plugins: [react()],
  server: { proxy: { "/api": process.env.ROUTER_URL || "http://localhost:8080" } },
});
