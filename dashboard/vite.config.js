import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Change the target to wherever your Rust SLM_Router server listens.
export default defineConfig({
  plugins: [react()],
  server: { proxy: { "/api": "http://localhost:8080" } },
});
