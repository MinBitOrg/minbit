# site/ — the MinBit explainer

A single static page (plain HTML, CSS, JS; no build step) published to GitHub Pages by
[`.github/workflows/pages.yml`](../.github/workflows/pages.yml). Preview locally by opening
`index.html`, or `python3 -m http.server -d site`.

Rules for anyone (agent or human) editing it:

- **Every factual claim links to the repo file it comes from** (`class="src"` links).
  `python3 scripts/check-site.py` fails if a linked file no longer exists. No claim without a source;
  if the repo doesn't say it, the page says so.
- **Works without JavaScript.** `main.js` only adds the heartbeat stepper.
- **Accessible:** WCAG AA contrast, a `<title>` and `<desc>` on every diagram, keyboard-reachable
  controls, readable at 360 px wide. Diagrams are 360 units wide on purpose, so their text stays
  full size on a phone.
- **Brand is not final.** All colours, fonts and radii are CSS variables at the top of
  `styles.css`; swap that block when the design system lands. Don't hard-code colours elsewhere.
- **Public-facing:** changes here carry `needs-human:release`.

The "Live today" table is a hand-written, dated snapshot. Generating it from `state/` is a proposed
follow-up (see the PR that introduced this folder).
