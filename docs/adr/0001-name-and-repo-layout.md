# 0001 — Name and repo layout: MinBit monorepo

**Status:** proposed (2026-12-26, MB-084). Merging this file does not accept it; the maintainer
accepts or rejects it by changing this line and its row in [the ADR index](README.md).

## Context

[The ADR index](README.md) lists 0001 as accepted at kickoff (2026-11-15), but no file recorded it.
This file writes down that decision from what was recorded at the time; it adds no new decision.

Sources:

- The maintainer's kickoff decisions (2026-11-15, rounds 2 and 3; kept in the "AI workspace" Claude
  Project, not in this repo). Its "First ADRs to decide" table gives 001 as *Product name and repo
  layout* (options: reuse MinBit or a new name; monorepo or multi-repo) with the lean
  "MinBit umbrella; GitHub org MinBitOrg; monorepo for the workspace".
- The repo as it stands: [README.md](../../README.md) (parts table),
  [state/projects.yaml](../../state/projects.yaml) (both projects in `MinBitOrg/minbit`, the
  Portal under `path: portal`), [CLAUDE.md](../../CLAUDE.md) §6 (where things live) and
  [genesis/README.md](../../genesis/README.md) (step 1 creates `MinBitOrg/minbit`).

Forces recorded at kickoff: Claude Code works best with one repository, one `CLAUDE.md` and
atomic PRs that cut across parts; "MinBit" was the name of an earlier proof of concept and a fresh
name was also considered.

## Decision

- **Name.** *MinBit* is the umbrella name, with two parts: **MinBit Workspace** (the agent team and
  the Rust core, [ADR-0002](0002-core-language-rust.md)) and **MinBit Portal** (the existing
  React/Vite stack configurator, seed of the environment factory). The GitHub organisation is
  **MinBitOrg**.
- **Repo layout.** One monorepo, `MinBitOrg/minbit`, with the Portal imported under `portal/`.
  Top-level parts: `core/`, `genesis/`, `state/`, `roles/`, `portal/`, `docs/adr/`, `site/`
  (see [README.md](../../README.md)).
- **Convention** (as recorded at kickoff). Monorepo by default; a separate repository only for a
  part with an independent release cycle or for a generated environment.

## Consequences

- ✅ One `CLAUDE.md`, one CI and one PR flow for every part; a change that spans the core, the
  state and the Portal lands as one reviewable PR.
- ✅ Every project the workspace knows is listed in [state/projects.yaml](../../state/projects.yaml)
  with its repo (and `path` inside it), so a later split only changes data, not the model
  ([ADR-0012](0012-world-model-representation.md)).
- ⚠️ The Portal's previous external UI-builder sync stopped with the import; UI work done in such a
  tool would go through a scratch repo and be ported by PR.
- ⚠️ The name and the mark are not yet cleared: a reverse-image and trademark check (TMview/EUIPO)
  is a gate in the `open-up` definition of done ([state/roadmap.yaml](../../state/roadmap.yaml)),
  before any public announcement.
- Related: [ADR-0006](0006-repo-topology-and-promotion.md) (where repos are hosted and how code is
  promoted).
