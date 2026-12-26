# 0006 — Repo topology and promotion

**Status:** proposed (2026-12-26, MB-084). Merging this file does not accept it; the maintainer
accepts or rejects it by changing this line and its row in [the ADR index](README.md).

## Context

[The ADR index](README.md) lists 0006 as accepted for Phase A at kickoff (2026-11-15), but no file
recorded it. This file writes down that decision from what was recorded at the time; it adds no new
decision.

Sources:

- The maintainer's kickoff decisions (2026-11-15; kept in the "AI workspace" Claude Project, not in
  this repo). The initial design had **Forgejo** for internal agent work and discussion and
  **GitHub** for public releases, with code *promoted* from one to the other through quality
  gates: agent PR on Forgejo → CI and AI review → auto-merge to internal main → release candidate →
  human approval → promoted to GitHub. Its "First ADRs to decide" table gives 006 as *Repo
  topology and promotion* with the lean "Phase A: GitHub only (public repos, branch protection,
  PR flow, release tags on approval); Forgejo comes back with C".
- The repo as it stands: [ADR-0003](0003-hosting-phase-a-claude-native.md) (Phase A,
  Claude-native, GitHub hosts repos, CI and review; option C is the long-term target),
  [ADR-0010](0010-human-in-the-loop-policy.md), [CLAUDE.md](../../CLAUDE.md) §2–§4,
  [docs/ci.md](../../docs/ci.md), [`.github/rulesets/main.json`](../../.github/rulesets/main.json)
  and [state/workspace.yaml](../../state/workspace.yaml) (`releases_allowed: false`).

Not recorded anywhere this run could read: what exactly a "release" of MinBit is (tag only, GitHub
release, built artifacts) and which quality gates promotion needs beyond the merge gate. Both are
left open below and asked in the PR.

## Decision

**Phase A: GitHub only.** There is no internal forge and no mirror.

- **Topology.** Repositories live in the **MinBitOrg** GitHub organisation and are public
  ([ADR-0001](0001-name-and-repo-layout.md): one monorepo by default).
- **Promotion inside the repo.** Agents work on `agent/<task-id>-<slug>` branches and never commit
  to `main`. A PR reaches `main` only through the protected branch: a PR with the required CI
  checks green and its review threads resolved ([docs/ci.md](../../docs/ci.md)).
  - **Auto-merge** needs more: the PR is a same-repo, non-draft `agent/*` PR with no
    `needs-human:*` label, a completed AI review on its current head, and no
    [ADR-0018](0018-site-change-approval.md) path changed (the full list is in
    [docs/ci.md](../../docs/ci.md#auto-merge)).
  - **Every other PR** (labeled, not reviewed by an AI, or not eligible) waits for the maintainer,
    who may merge it by hand.
- **Promotion to a release.** A release needs the maintainer's approval (`needs-human:release`);
  agents never create tags or releases, and today releases are off (`releases_allowed: false`).
  The kickoff lean names release *tags* on approval; whether a release is only a tag on `main` or
  also a GitHub release or built artifacts is **not decided** (see Context).
- **Later (option C).** Forgejo for internal agent work and a promotion pipeline with quality
  gates to GitHub come back for review when the workspace moves to option C. That is a future
  decision, not part of this one.

## Consequences

- ✅ One forge, one CI and one review flow; nothing to keep in sync between an internal and a
  public repository.
- ✅ Everything agents do is public and reviewable by default (glass box,
  [README.md](../../README.md) principles).
- ⚠️ There is no private staging area: work in progress is visible as soon as a PR opens, so the
  hard rules on secrets and outbound actions ([CLAUDE.md](../../CLAUDE.md) §4) carry the weight a
  private forge would.
- ⚠️ The release process itself is not written yet; it is part of the `open-up` definition of done
  ([state/roadmap.yaml](../../state/roadmap.yaml)).
