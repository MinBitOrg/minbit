# 0004 — Agent runtimes (Phase A)

**Status:** proposed (2026-12-26, MB-085). Merging this file does not accept it; the maintainer
accepts or rejects it by changing this line. [The ADR index](README.md) already shows the kickoff
decision as accepted (Phase A); this file is the write-up of that decision awaiting the maintainer's check.

## Context

[The ADR index](README.md) lists 0004 as accepted for Phase A at kickoff (2026-11-15), but no file
recorded it. This file writes down that decision from what was recorded at the time; it adds no new
decision. Its scope is Phase A only.

Sources:

- The maintainer's kickoff decisions (2026-11-15; kept in the "AI workspace" Claude Project, not in
  this repo). Its "First ADRs to decide" table gives 004 as *Agent runtimes and OpenClaw's role*
  (options: Claude Code, Codex CLI, OpenHands, OpenClaw) with the lean "Claude Code (cloud sessions
  + scheduled tasks) as primary worker; Codex as second if your ChatGPT plan includes it; OpenClaw
  deferred to C (it can't use the Claude subscription)". Its non-goals include "writing our own LLM
  agent loop where mature runtimes exist; we orchestrate them instead".
- [ADR-0003](0003-hosting-phase-a-claude-native.md) (Claude-native hosting),
  [ADR-0016](0016-subscription-usage-policy.md) (official clients only; OpenClaw cannot use Claude
  subscription limits since 4 April 2026).
- [docs/research/2026-11-16-codex-in-claude-cloud.md](../research/2026-11-16-codex-in-claude-cloud.md)
  (MB-006): the Codex CLI installs in a cloud session, but the session cannot reach OpenAI hosts;
  recommendation "park".

## Decision

- **Primary runtime: Claude Code**, as cloud sessions started by a Claude scheduled task (the
  heartbeat, [genesis/heartbeat-prompt.md](../../genesis/heartbeat-prompt.md)) or by the
  maintainer. Every runtime follows the same loop from [CLAUDE.md](../../CLAUDE.md) §2: read the
  repo, `minbit next`, claim, branch, PR, ledger entry.
- **Second runtime: Codex CLI**, only if the ChatGPT plan allows it and only through its official
  client (ADR-0016). Parked for Phase A: MB-006 found it cannot reach a model from a cloud session.
- **OpenClaw: deferred** to the long-running phase (option C, `open-up` in
  [state/roadmap.yaml](../../state/roadmap.yaml)); it would need API keys, not the Claude
  subscription.
- **OpenHands:** listed as an option at kickoff, but no phase was recorded for it; this ADR leaves
  it undecided.
- **No own agent loop.** MinBit's Rust core ([ADR-0002](0002-core-language-rust.md)) orchestrates
  runtimes through repo state; it does not call an LLM itself.

## Consequences

- ✅ One runtime to support in Phase A; the loop lives in repo files, so a second runtime only has to
  follow the same steps ([ADR-0005](0005-orchestration-and-durable-state.md): a runtime "is a worker if it does the same steps").
- ⚠️ Throughput and availability depend on one vendor's subscription limits (ADR-0016).
- ⚠️ No "runtime adapter" exists yet: the kickoff's pluggable adapter is not built, and nothing in
  the repo records when it will be.
