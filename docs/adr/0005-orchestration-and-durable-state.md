# 0005 — Orchestration and durable state beyond Phase A

**Status:** proposed (2026-12-05, MB-011)

## Context

Phase A (ADR-0003) orchestrates with almost nothing:

| Concern | Phase A today |
|---|---|
| Scheduler | one Claude scheduled task, every 2 h, max 8 runs/day (`state/workspace.yaml`) |
| Dispatcher | the session itself: `minbit next --prs`, then `minbit claim` |
| Concurrency | one session per heartbeat; WIP limit of 5 open `agent/*` PRs |
| Coordination | git + GitHub PRs; CI and the automerge gate decide merges |
| Durable state | files in git (ADR-0012): workspace, tasks, ledger, ADRs |
| Recovery | none needed so far: a failed run leaves no PR and the next heartbeat starts over |

*Validated* problems seen during the genesis run (Nov–Dec 2026):

- Parallel PRs conflict on shared state files (#19, #29, #30) → being fixed by MB-018 (one file per
  task) and MB-015 (one ledger file per run).
- Gate stalls and `startup_failure` runs need an integrator step in every heartbeat (MB-019).
- A claim is permanent: `claim` sets `in_progress` with no expiry, and `reconcile` only acts on
  tasks that have a PR. A session that dies after claiming leaves the task stuck until a human
  notices.

What Phases B and C (`docs/world-model/examples/roadmap.yaml`) add:

- **B — multi-project:** a second project, non-Claude agents (ADR-0015), on-demand environments
  (ADR-0017) → several workers in parallel, on different runtimes.
- **C — open up / long-running:** an always-on host, OpenClaw, Matrix/Signal notifications, GitHub
  webhooks instead of polling.

Constraints: host-neutral (Principle 6), cost-aware (ADR-0016), no new dependency without
`needs-human:dependency`, and every run must stay reviewable from a phone.

## Options considered

| Option | For | Against |
|---|---|---|
| **1. Stay git-only, add more scheduled tasks** | zero infra, works today | claim races grow with workers; no expiry; polling only |
| **2. Workflow engine as source of truth** (Temporal, Restate, …) | durable execution, retries, timers built in | a server to run and back up; state leaves git, so agents and the phone lose the glass box; heavy for < 10 workers |
| **3. Queue / KV as coordinator** (NATS, Redis) | fast leases, push dispatch | second source of truth to reconcile with git; infra in Phase B |
| **4. GitHub Actions as orchestrator** | already there, cron + `workflow_dispatch` | vendor coupling; Actions minutes; cannot host Claude subscription sessions (ADR-0016) |
| **5. Git stays the truth; add leases now, a small `minbit serve` dispatcher in Phase C** | one source of truth throughout; each step is small and reversible | git is slow for high-frequency coordination; we build a little ourselves |

## Decision (proposed)

**Option 5. Git is the only source of truth for the world model in every phase.** Anything else
(databases, queues, control-plane memory) is a *derived* or *transient* view that can be thrown away
and rebuilt from the repo.

### Durable state by kind

| Kind | Examples | Where, all phases |
|---|---|---|
| World model | workspace, projects, roadmap, tasks, ADRs | git (ADR-0012) |
| Run events | ledger entries | git, one file per run (MB-015) |
| Coordination | claims / leases | git, on the task (A/B); control-plane memory, written back to git (C) |
| Read models | queries for digest, portal, site | derived: rebuilt from git on demand (SQLite/DuckDB allowed, never committed) |
| Transcripts, CI logs | session and run links | external; only the link is stored |
| Environment state | IaC state of generated environments | open — decided in ADR-0017 |
| Secrets | tokens, keys | never in git — ADR-0011 |

### Orchestration by phase

1. **Phase A (now): no change.** The heartbeat is scheduler and dispatcher.
2. **Phase A→B: claims become leases.** A claim records `claimed_at` and expires after a TTL
   (proposal: 2 heartbeat intervals). `reconcile` returns an expired `in_progress` task with no open
   PR to `queued` and writes a ledger line. This removes the stuck-task failure without new infra.
3. **Phase B: a worker contract, not a platform.** Any runtime (Claude session, Codex CLI,
   OpenClaw) is a worker if it does the same five steps: read the repo → `minbit next` → lease →
   branch + PR → ledger. More parallelism = more scheduled triggers (per project or per role),
   within the budget. Lease conflicts are settled by git: the push that loses the race re-runs
   `next`.
4. **Phase C: `minbit serve`.** A single Rust binary on the long-running host that runs the same
   commands in a loop, reacts to GitHub webhooks, hands tasks to workers and keeps an in-memory /
   SQLite read model rebuilt from git at start. It holds no state that is not in git or derivable
   from it, so it can be killed and restarted at any time.

### Run rules (all phases)

- **Idempotent runs.** A run can be repeated from the repo state alone; a crashed run is handled by
  lease expiry plus a later run, not by resuming in-flight memory.
- **One task per run** (CLAUDE.md §2.7) stays the unit of work and of review.

### When to revisit (move to option 2 or 3)

Re-open this ADR if any of these holds for two consecutive weeks (measured from the ledger):
more than 5 lease conflicts a week, more than 10 concurrent workers, or a task needs a multi-step
workflow longer than one session (e.g. waiting days for an external event).

## Consequences

- ✅ The glass box survives every phase: the phone, agents and CI read the same files.
- ✅ No new service or dependency until Phase C, and then only our own binary.
- ✅ Stuck claims get fixed with a small change (lease TTL), independent of the hosting choice.
- ⚠️ Git is a slow coordinator; fine for a handful of workers, not for dozens (see revisit triggers).
- ⚠️ The lease fields change the task format → `needs-human:schema` on the implementing PR.
- ⚠️ More scheduled triggers in Phase B raise usage → `needs-human:spend` when proposed.
- ⚠️ We build a small dispatcher instead of using a workflow engine; durable timers and retries
  are limited to what lease expiry gives us.

## Follow-ups (filed after MB-018 lands, as one file per task)

- Builder: lease TTL on claims + `reconcile` returns expired claims to `queued` (`needs-human:schema`).
- Planner: write the worker contract as `docs/worker-contract.md` once a non-Claude worker is planned.
- Phase C only: spike `minbit serve` (webhooks, derived read model).
