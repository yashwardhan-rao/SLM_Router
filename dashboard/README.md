# SLM Router Dashboard

React + Vite dashboard for the SLM_Router Rust backend.

    cd dashboard
    npm install
    npm run dev

Opens on http://localhost:5173. It charts the router's `GET /api/requests`
(the newest 500 request-log rows; `slm-router stats` reads the whole log) and
shows demo data while no router has answered. Under the title it shows each
tier's circuit breaker from `GET /health` (routers from 1.4.0 on; older ones
have none, and the line stays hidden).
Set `ROUTER_URL` to the router's address (default `http://localhost:8080`) and,
if the router requires a key (`ROUTER_API_KEY` set where it runs), `ROUTER_API_KEY` to that key:

    ROUTER_URL=http://localhost:8090 ROUTER_API_KEY=... npm run dev

In PowerShell:

    $env:ROUTER_URL = "http://localhost:8090"; $env:ROUTER_API_KEY = "..."; npm run dev

This is a dev server; it is not built into or served by the router.
