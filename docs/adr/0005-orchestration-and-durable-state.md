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
| Recovery | none: a run that dies before claiming is simply retried; one that dies after `claim` leaves the task stuck in `in_progress` (see below) |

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
2. **Phase A→B: claims become leases.** Until this lands, Phase A keeps today's behaviour
   (`reconcile` skips `in_progress` tasks; no expiry). The lease protocol:
   - **Acquire (atomic, before any work).** The worker creates the branch `lease/<task-id>` on
     GitHub with a create-only push (`git push --force-with-lease=lease/<task-id>: origin
     HEAD:lease/<task-id>`, i.e. "fail if the ref exists"). Ref creation on the remote is the single
     serialization point: of two workers in separate clones, exactly one push succeeds; the loser
     re-runs `next`. The lease commit holds `holder` (session), `acquired_at` and `expires_at`.
   - **Visible.** `next` skips tasks with a live `lease/*` ref, the same way it already skips tasks
     with an open agent PR (MB-014). No push to `main` is needed.
   - **Renew.** A worker that is still busy pushes a new commit to its own lease ref
     (fast-forward only) before `expires_at`, extending it by one TTL. TTL proposal: 2 heartbeat
     intervals (4 h), well above a normal session.
   - **Fence.** Before opening its PR, the worker re-reads `lease/<task-id>` and proceeds only if
     the `holder` is still itself **and** the lease is unexpired with at least 30 min left
     (renewing first if needed); otherwise it stops and records `lease_lost`. This check is only an
     early exit: a worker can still stall between the check and the PR.
   - **Accept (the real fence).** A result is accepted at **merge**, not at PR open. The PR body
     carries the lease commit SHA; the automerge gate merges only if `lease/<task-id>` still points
     at that commit's descendant with the same `holder` and is unexpired. A PR whose lease changed
     hands or expired is never merged; `reconcile` closes it and records `lease_lost`. Because only
     one holder can own the ref at a time and the gate checks at merge, two results for one task
     can never both land.
   - **Expire.** `reconcile` deletes an expired lease ref whose task has no open PR, returns the
     task to `queued` and records `lease_expired`. The PR opening (or merge) releases the lease.
3. **Phase B: a worker contract, not a platform.** Any runtime (Claude session, Codex CLI,
   OpenClaw) is a worker if it does the same steps: read the repo → `minbit next` → acquire lease →
   branch + PR (after the fence check) → ledger → release. More parallelism = more scheduled
   triggers (per project or per role), within the budget.
4. **Phase C: `minbit serve`.** A single Rust binary on the long-running host that runs the same
   commands in a loop, reacts to GitHub webhooks, hands tasks to workers and keeps an in-memory /
   SQLite read model rebuilt from git at start. It holds no state that is not in git or derivable
   from it, so it can be killed and restarted at any time.

### Run rules (all phases)

- **Idempotent runs.** A run can be repeated from the repo state alone; once leases land, a crashed
  run is handled by lease expiry plus a later run, not by resuming in-flight memory. (Before that,
  a stuck `in_progress` task needs a manual `set-status queued`.)
- **One task per run** (CLAUDE.md §2.7) stays the unit of work and of review.

### When to revisit (move to option 2 or 3)

Re-open this ADR if any of these holds for two consecutive weeks: more than 5 lease conflicts a
week, more than 10 concurrent workers, or a task needs a multi-step workflow longer than one
session (e.g. waiting days for an external event).

These are measured from the ledger, which today cannot do it. The lease follow-up must add
(`needs-human:schema`): outcomes `lease_conflict` (lost the acquire race), `lease_lost` (failed
the fence) and `lease_expired`, each with `task`, `session` and `ts`; and `started_at` / `ended_at`
plus a `worker` id (runtime + session) on every run, so concurrent workers can be reconstructed by
overlapping intervals.

## Consequences

- ✅ The glass box survives every phase: the phone, agents and CI read the same files.
- ✅ No new service or dependency until Phase C, and then only our own binary.
- ✅ Stuck claims and claim races get fixed with git refs alone, independent of the hosting choice.
- ⚠️ `lease/*` branches must be creatable by agents and not caught by `agent/*` rules; check the ruleset before implementing.
- ⚠️ Git is a slow coordinator; fine for a handful of workers, not for dozens (see revisit triggers).
- ⚠️ The lease fields change the task format → `needs-human:schema` on the implementing PR.
- ⚠️ More scheduled triggers in Phase B raise usage → `needs-human:spend` when proposed.
- ⚠️ We build a small dispatcher instead of using a workflow engine; durable timers and retries
  are limited to what lease expiry gives us.

## Follow-ups (filed after MB-018 lands, as one file per task)

- Builder: lease protocol (acquire, renew, fence, expire) + the ledger fields above (`needs-human:schema`).
- Planner: write the worker contract as `docs/worker-contract.md` once a non-Claude worker is planned.
- Phase C only: spike `minbit serve` (webhooks, derived read model).
