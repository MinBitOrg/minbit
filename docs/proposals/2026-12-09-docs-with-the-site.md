# Proposal: publishing the repo docs with the explainer

**Task:** MB-034 · **Role:** planner · **Date:** 2026-12-09 · **Status:** proposed

## Answer

**Keep linking to GitHub; do not render docs as pages yet.** GitHub already renders every doc
(tables, code blocks, relative links between docs) on a phone, there is one copy of each doc, and
it needs no dependency and no change to the deploy. Rendering them ourselves would need a Markdown
dependency (or a hand-written parser) plus a change to the site generator and `pages.yml`, all of
which wait for the maintainer, for little gain today. One small follow-up makes the existing links
complete (MB-057).

## What exists today (validated, `main` at d5deb1f)

- The page already links docs to GitHub: `docs/ci.md`, `CLAUDE.md`, `genesis/README.md`, the
  `roles/` and `docs/adr/` folders, and three ADRs by name. The "All resources" card lists the
  manual, decision records, state and the portal, but not roles, genesis or CI.
- The doc set is about 960 lines of Markdown in `docs/adr/`, `roles/`, `genesis/` and `docs/ci.md`.
  It uses tables, fenced code, and relative links between docs (e.g. `../ci.md#auto-merge`).
- `scripts/check-site.py` already fails a PR when a linked repo file disappears.
- `core/` has six runtime dependencies; none renders Markdown.

## Options

| | Option | Dependency? | Labels the build PR needs | Cost and risk |
|---|---|---|---|---|
| **(a)** | **GitHub links** (recommended). Add roles, genesis, CI and the ADR index to "All resources" | None | Probably none under ADR-0018 (links only); labelled `needs-human:release` to be safe | Smallest. Readers leave the page for GitHub |
| (b) | Render in `minbit site` with `pulldown-cmark` (0.13.6, MIT, `default-features = false, features = ["html"]`) | Yes, one crate plus its few transitive crates | `needs-human:dependency`, `needs-human:release` (generator output) | Relative links must be rewritten, raw HTML in Markdown must be dropped, pages need the site's styles. About one builder PR plus a styling PR |
| (c) | Render in CI with an external tool (Pandoc, Jekyll) or GitHub's `/markdown` API | A CI tool, or a network call at deploy | `needs-human:dependency`, `needs-human:security` (`pages.yml`), `needs-human:release` | Adds a moving part to the deploy; the API option sends repo text to a service at build time |
| (d) | Hand-written Markdown subset renderer in Rust | None | `needs-human:release` | No dependency, but we would own a parser; tables and nested lists are where it breaks |

Licence: `pulldown-cmark` declares MIT (validated, `cargo info pulldown-cmark`). MIT code can be
used in an AGPL project ([ADR-0014](../adr/0014-licence-agpl.md)); the build PR re-checks its
transitive crates (hypothesis: all MIT or Apache-2.0).

## When to revisit

Pick (b) if the explainer needs docs that read in the site's own look, offline, or without GitHub
(for example a self-hosted MinBit). It is the least-regret rendering path: one well-known crate,
no network at deploy, and the generator already escapes and filters what it writes.

## Planned tasks

| Task | What | Labels |
|---|---|---|
| MB-057 | `site:` add roles, genesis, CI and the ADR index (`docs/adr/README.md`) to "All resources" | `needs-human:release` |
| MB-058 | `minbit claim` rejects a task whose dependencies are not finished (review finding on #116) | none |
