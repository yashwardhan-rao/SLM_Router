# SLM Router Dashboard

React + Vite dashboard for the SLM_Router Rust backend.

    cd dashboard
    npm install
    npm run dev

Opens on http://localhost:5173. It shows demo data until your backend answers
`/api/stats` and `/api/requests` (set the proxy target in `vite.config.js`).
Match the field names in `src/api.js` to what your Rust server returns.
