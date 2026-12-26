# 0009 — Observability (Phase A)

**Status:** proposed (2026-12-26, MB-085). Merging this file does not accept it; the maintainer
accepts or rejects it by changing this line. [The ADR index](README.md) already shows the kickoff
decision as accepted (Phase A); this file is the write-up of that decision awaiting the maintainer's check.

## Context

[The ADR index](README.md) lists 0009 as accepted for Phase A at kickoff (2026-11-15), but no file
recorded it. This file writes down that decision from what was recorded at the time; it adds no new
decision. Its scope is Phase A only.

Sources:

- The maintainer's kickoff decisions (2026-11-15; kept in the "AI workspace" Claude Project, not in
  this repo). Its "First ADRs to decide" table gives 009 as *Observability stack* (options:
  Langfuse, Arize Phoenix, OTel + Grafana) with the lean "Phase A: run ledger in repo + session
  transcripts; Langfuse self-hosted + OTel with C". Goal G3: full observability of agents and LLM
  usage, plus a daily digest for the maintainer. Notifications: push from scheduled tasks plus a
  GitHub digest issue.
- [README.md](../../README.md) principle 4 ("every run leaves a PR, a ledger entry and a transcript
  link"), [CLAUDE.md](../../CLAUDE.md) §2 step 6 and §5, [genesis/heartbeat-prompt.md](../../genesis/heartbeat-prompt.md)
  step 6 (digest), [ADR-0005](0005-orchestration-and-durable-state.md) (transcripts and CI logs
  stay external; only links are stored).

## Decision

- **Run ledger in the repo.** One JSON file per run under `state/ledger/YYYY-MM/`
  ([schema](../../state/schema/ledger-entry.schema.json)): task, outcome and one-line summary
  (required), plus PR, session link, model and usage estimate when the run passes them (optional
  in the CLI). It is committed on the run's branch. Idle heartbeat runs write no entry.
- **Transcripts stay with the host.** Claude Code session transcripts are not copied into the repo;
  the ledger's `session` field (when given) and the task's `claimed_by` link to them. A skipped or
  idle run that claims nothing may leave no transcript link in the repo.
- **Digest.** The pinned GitHub issue "MinBit digest" (#15) is rewritten once a day by the first
  heartbeat after 08:00 Europe/Brussels; only the current digest is kept in the issue body (earlier
  versions stay in the issue's edit history). Phone notifications are a feature of the Claude
  scheduled task host, not of this repo: nothing here implements or tests them.
- **Later.** Langfuse (self-hosted) and OpenTelemetry for LLM traces come with option C.

## Consequences

- ✅ No infrastructure to run; the history of every run that does work is in git and reviewable in PRs.
- ⚠️ No token-level traces or latency data in Phase A; usage is the ledger's estimate (ADR-0008).
- ⚠️ Transcript links depend on the host keeping them; the ledger summary is the durable record.
