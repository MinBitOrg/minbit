# site/ — the MinBit explainer

One static page (plain HTML, CSS, JS; no build step, no external requests), live at
<https://minbitorg.github.io/minbit/>, published by [`.github/workflows/pages.yml`](../.github/workflows/pages.yml).
Preview: `python3 -m http.server -d site`. Check: `python3 scripts/check-site.py`
(`--cited` lists the repo files the page links to).

## Rules for anyone (agent or human) editing it

- **Every factual claim links to the repo file it comes from** (`class="src"` links). The checker
  fails if a linked file no longer exists. If the repo doesn't say it, the page says so.
- **The MinBit design system is the source for every visual choice.** Tokens at the top of
  `styles.css` mirror its `tokens.json`; change them there first. Mono for headings, labels and
  numbers; sans for reading. No shadows, gradients, pills or circles. Status is a bracketed word
  (`[ok]`, `[run]`, `[warn]`, `[review]`) plus its colour, never colour alone.
- **Logo files in `assets/logo/` are byte-identical copies** from the design system. Never
  recolour or redraw them; swap on-dark/on-light files instead.
- **Only the bit moves, and it moves in steps.** No easing, no fades. `prefers-reduced-motion`
  gets the static page.
- **Works without JavaScript**: finished mark, complete illustrations, full step list.
- **Accessible:** WCAG AA contrast, `<title>` + `<desc>` on every diagram, keyboard-reachable
  controls, readable at 360 px. Diagrams are 360 units wide so their text stays full size on a phone.
- **Public-facing:** new claims, new sections and design changes carry `needs-human:release`;
  factual refreshes do not (see *Approval* below).

## Image plan: one picture per section

Block art built from the logo's own parts (squares and 2 x 6 bars on the mark's grid), with at
most one lit bit per picture. Each picture places its pieces in order when it scrolls into view.

| # | Section | Picture | What it should make clear |
|---|---|---|---|
| 01 | What it is | The mark on its construction grid | Two hands, one bit: work is handed over, not hidden |
| 02 | Heartbeat | Flow diagram; the bit steps through one run | One run = one small piece of work, with a fork at the end |
| 03 | Lifecycle | State diagram, `[run]` and `[warn]` zones | There is an off switch and it is one command |
| 04 | Team | Four figures, the bit between builder and reviewer | Roles are separate; a change is passed for review |
| 05 | Human gate | Two lanes: one flows, one stops at a bar before a figure | Routine work merges; six kinds of change wait for a person |
| 06 | Status | Runs from the ledger, one square each; the latest run is the bit (generated) | Every run is written down; real CLI output next to it |
| 07 | Roadmap | Tasks by milestone, one square each; done ink, the rest dashed (generated) | How far each milestone is, straight from the task files |
| 08 | Run your own | Empty grid, figures as dashed outlines, first bit placed | Genesis starts from nothing but this repository |
| end | Finale | The complete mark | The thing that was being built all along |

## The build

The mark in the rail (desktop) or header (phone) assembles as the page is read: 32 squares over
64 scroll steps. The bit steps left, centre, right, centre, and places one square on each side
step. At the end it returns to centre and stays, as the design system's "done" state requires.
It is decorative (`aria-hidden`) and never carries information the text doesn't.

## Keeping it in sync

The page must stay true, simple and easy to read as MinBit changes, without the maintainer
editing it. Three layers do that, from cheap and automatic to slow and careful. Tasks MB-029 to
MB-035 build them (milestone `live`).

| Layer | When | Who | What it keeps right |
|---|---|---|---|
| **1. Generated** | Every deploy: each merge to `main` plus once a day | `pages.yml` runs `minbit site` (no agent, no tokens) | Status table, task counts per milestone, last runs, roadmap with definitions of done, and two progress pictures drawn from `state/` |
| **2. Checked** | Every PR | CI (`check-site.py`) | Every `src:` link resolves; diagrams have text; colours and logos match `brand/`; the six labels match `state/workspace.yaml` |
| **3. Reviewed** | After a merged PR changes a file the page cites (the heartbeat queues a task); and once a week | Builder task per change; weekly docs audit by the reviewer role, which files its findings as tasks | Hand-written text: claims, plain language, pictures still telling the truth |

### Rules for each layer

- **Generated parts** sit between `<!-- minbit:NAME -->` and `<!-- /minbit:NAME -->` markers in
  `index.html`: `cli` (`minbit status` and `minbit next`; the deploy passes the open PRs, so
  `next` skips tasks that already have one), `status` (rows derived from
  `state/workspace.yaml`, the task list and the ledger; the hand-written rows below it are not
  generated), `runs` (last five ledger entries), `roadmap` (each milestone with its definition
  of done and task counts), and the two progress pictures `runs-art` and `tasks-art` (whole
  `<figure>`s, MB-031). The committed text between the markers is a dated fallback; the deploy
  replaces it (`pages.yml` runs `minbit site` and uploads its output, MB-030). Generated output is never committed, so parallel agent PRs cannot conflict on it.
- **The generator** is `minbit site --out <dir>` (`core/src/site.rs`): it copies `site/` to a new
  or empty directory and fills the blocks there; `site/` itself is never changed. It fails, and
  writes nothing, on a marker it does not know, a block without a marker, or an unclosed marker.
  Text from `state/` is HTML-escaped and only links to this repository's PRs are kept.
  Preview (a fresh directory each time, since the output must be new or empty):
  `cd core && d=$(mktemp -d) && cargo run -q -- site --out "$d/site" && python3 -m http.server -d "$d/site"`.
- **Progress pictures** use the image plan's block-art rules, including at most one lit bit per
  picture. Tasks: one square per task, grouped by milestone; done = `ink`, queued = dashed
  outline, and the single `bit` square is the task in progress (else the first in review, else
  the latest done by the ledger); cancelled tasks are left out. Runs: one `ink` square per run
  from the ledger (the last 48, oldest first), titled with its status word; the latest run is
  the bit. Both use 12 squares to a row, so they grow downwards, never wider than a phone.
- **Queueing refresh tasks is idempotent.** Each heartbeat looks at PRs merged in the last 7 days
  that changed a cited file or `docs/`, also when they touched `site/` (the builder may conclude
  nothing needs changing), and queues `site: refresh after #N` only if no task with that title
  exists. A crashed or overlapping run therefore neither loses nor duplicates work. "Cited" means
  a file the page links to (`check-site.py --cited`); cited directories such as `state/` do not
  count. The command is `minbit site-refresh` with `scripts/merged-files.sh`; each queue PR comes
  from a fresh branch `agent/site-refresh-queue-<UTC timestamp>`, and while one (or one from the
  legacy branch `agent/site-refresh-queue`) is open, nothing more is queued ([heartbeat prompt](../genesis/heartbeat-prompt.md), step 4).
- **A doc refresh task** changes only the sections whose sources changed, keeps every claim
  linked, separates what exists from what is planned, and updates the dates it touches.
- **The weekly audit** reads the page top to bottom on a 360 px screen, checks each claim against
  its source, and files each problem as a task titled `site: …` (same deduplication by title). The
  digest then shows them like any other task. The audit never edits the page itself.
- **Approval** ([ADR-0018](../docs/adr/0018-site-change-approval.md)): generated content,
  factual refreshes of existing claims and meaning-neutral fixes merge like any agent PR. New
  sections or claims, removed caveats, look and brand changes, and changes to the generator's
  output or to the deploy carry `needs-human:release`. When unsure, label.
  Since MB-030, `pages.yml` deploys on every push to `main` (no path filter) and daily at
  05:17 UTC. Known gap: a merge done by `automerge.yml` (as `github-actions[bot]`) triggers no
  `push` run, as GitHub suppresses events from `GITHUB_TOKEN`; those changes appear at the next
  human merge or the daily run, unless a heartbeat dispatches `pages.yml` first: each heartbeat
  does so when no `pages.yml` run exists for the current `main` commit
  ([heartbeat prompt](../genesis/heartbeat-prompt.md), step 3), so a deploy is attempted within
  one heartbeat interval. Publishing still needs that run to succeed: a failed run is reported in
  the digest, not retried, so the page stays stale until it is fixed or the next deploy succeeds.

### Docs published with the site

Later, the explainer links to readable versions of the repo's own docs: decisions (`docs/adr/`),
roles, genesis and CI. Whether they are rendered as pages here or stay links to GitHub, and whether
that needs a Markdown dependency, is proposed in
[docs/proposals/2026-12-09-docs-with-the-site.md](../docs/proposals/2026-12-09-docs-with-the-site.md)
(MB-034): keep linking to GitHub for now.

## Third-party files

`assets/fonts/`: JetBrains Mono and IBM Plex Sans (latin subsets, from the `@fontsource` npm
packages v5.3.0), under the SIL Open Font License 1.1; licence texts sit next to them. They are
self-hosted so the page makes no request to any other site.

The fallbacks in the generated blocks (terminal sample, roadmap, part of the "Live today" table)
are hand-written, dated snapshots (last: 7 December 2026). Since MB-030 the deploy replaces them with
output generated from `state/` by `minbit site`, so the fallbacks show only in a local preview of
`site/` as is.
