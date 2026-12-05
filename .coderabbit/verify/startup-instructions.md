# MinBit Portal — startup instructions for CodeRabbit Verify

- **App:** MinBit Portal (`portal/`), a static React + Vite single-page app. No backend, database or external services.
- **URL:** `http://127.0.0.1:8080/` (port from the `PORT` variable, default `8080`). Served by `vite preview` from the production build in `portal/dist`.
- **Ready when:** `curl -fsS http://127.0.0.1:8080/` returns HTML containing `<div id="root">` and `<title>MinBit Portal` (the startup script waits for this). The page then renders the MinBit landing page in a browser.
- **Routes to check:** `/`, `/marketplace`, `/marketplace/:id`, `/wizard`, `/docs`, `/docs/getting-started`, `/docs/services`, `/docs/installation`, `/support`, `/agent`. Unknown paths render the in-app 404 page.
- **Accounts / sign-in:** none. The portal has no authentication.
- **Secrets:** none required.
- **Logs:** `/tmp/minbit-portal.log`; server PID in `/tmp/minbit-portal.pid`.
- **Unit tests (optional):** `cd portal && npm test` (Vitest), `npm run lint`.
