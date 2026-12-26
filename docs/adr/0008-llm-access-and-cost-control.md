# 0008 — LLM access and cost control (Phase A)

**Status:** proposed (2026-12-26, MB-085). Merging this file does not accept it; the maintainer
accepts or rejects it by changing this line and its row in [the ADR index](README.md).

## Context

[The ADR index](README.md) lists 0008 as accepted for Phase A at kickoff (2026-11-15), but no file
recorded it. This file writes down that decision from what was recorded at the time; it adds no new
decision and changes no budget or model choice. Its scope is Phase A only.

Sources:

- The maintainer's kickoff decisions (2026-11-15; kept in the "AI workspace" Claude Project, not in
  this repo). Its "First ADRs to decide" table gives 008 as *LLM access and cost control* (options:
  subscriptions vs API; LiteLLM gateway; routing policy) with the lean "Phase A: subscriptions
  through official clients only, usage logged per run; LiteLLM + API keys when moving to C or
  opening to users". Its target component list names a LiteLLM proxy (virtual keys, per-agent and
  per-project budgets, routing, caching), provider spend alerts and a global kill switch.
- [ADR-0016](0016-subscription-usage-policy.md) (subscription usage policy),
  [state/workspace.yaml](../../state/workspace.yaml) (`budget`), [CLAUDE.md](../../CLAUDE.md) §2
  step 6 (ledger with `--model` and `--usage-estimate`), §3 (`needs-human:spend`) and §4 (provider
  terms).

## Decision

- **Access.** Phase A uses the maintainer's subscriptions through official clients only
  (ADR-0016): no API keys, no gateway, no spoofed clients, no limit workarounds.
- **Usage logged per run.** Every run writes a ledger entry with `model` and `usage_estimate`
  (`low`/`medium`/`high`, [state/schema/ledger-entry.schema.json](../../state/schema/ledger-entry.schema.json));
  `minbit usage` summarises the last 7 days and the digest copies it.
- **Budget** is the one in [state/workspace.yaml](../../state/workspace.yaml): plan, heartbeat
  interval, runs per day and the upgrade trigger (ADR-0016). Anything that would raise cost is
  `needs-human:spend`.
- **Stop control.** The lifecycle modes `paused` and `stopped` (`minbit pause` / `stop`) halt all
  work; a run that hits a usage limit records `rate_limited` and stops.
- **Later.** A LiteLLM gateway with API keys, per-agent and per-project budgets and routing comes
  when MinBit moves to option C or serves anyone other than the maintainer (ADR-0016 rule 5).

## Consequences

- ✅ No pay-per-token spend in Phase A; cost is the flat subscription.
- ✅ Usage is visible per run without extra tooling.
- ⚠️ Usage is an estimate, not a token count: subscriptions expose no per-run figures to the agent.
- ⚠️ No model routing in Phase A: the model is whatever the scheduled task or session uses.
- Not backed by a repo source: a money ceiling for later API spend. The kickoff gives a reference of
  about €100–150/month for LLMs; nothing in the repo records it, so this ADR does not adopt it.
