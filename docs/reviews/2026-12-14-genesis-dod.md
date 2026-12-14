# mvp-genesis — definition of done check (14 Dec 2026)

Maintainer-requested review. Evidence collected 14 Dec 2026, 08:45–09:30 UTC, on `main` at
`020690f`. Window under review: **22 Nov – 13 Dec 2026** (22 days). Days are UTC; counting them in
Europe/Brussels time gives the same result.

## Verdict (phone)

1. **[warn]** CI green on main with required checks enforced
2. **[fail]** Heartbeat runs unattended 22 Nov – 13 Dec 2026 with a daily digest
3. **[warn]** Every task in state/ and validated in CI, every run from the ledger, every decision has an ADR

Not every item is `[ok]`, so this PR **leaves `state/roadmap.yaml` unchanged**. Note that
`mvp-genesis` already says `status: done`. It was set that way when the file was created in #70
(7 Dec), and `state/workspace.yaml` has said "mvp-genesis complete" since 5 Dec. Both were set
before the window ended. You have to decide what to do about that (see [Decisions for you](#decisions-for-you)).

---

## 1. CI green on main with required checks enforced: [warn]

**Validated**

- The ruleset `main-merge-gate` (id 27339584) is `active` on `~DEFAULT_BRANCH` with an empty
  `bypass_actors` list (`gh api repos/MinBitOrg/minbit/rulesets/27339584`). It requires `rust`,
  `state`, `portal` and `automerge-gate` (GitHub Actions, 15368) and `CodeRabbit` (347564). It also
  blocks deletion and non-fast-forward pushes, requires a PR and requires review threads to be
  resolved. It matches [`.github/rulesets/main.json`](../../.github/rulesets/main.json) and
  [docs/ci.md](../ci.md). `gh api repos/MinBitOrg/minbit/rules/branches/main` returns the same
  rules. The ruleset was last updated on 19 Nov, before the window.
- The latest `ci` run on `main` is green:
  [run 48977546648](https://github.com/MinBitOrg/minbit/actions/runs/48977546648) (`356dab2`,
  12 Dec). Of 27 `ci` runs on `main`, 26 succeeded. The one failure was `rust` on `8d31e0c`
  ([run 47808948703](https://github.com/MinBitOrg/minbit/actions/runs/47808948703), 7 Dec), and
  later runs are green.
- Local run on `main` HEAD `020690f` (this session):
  - `rust`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
    passed (52 tests). `cargo run -q -- validate` printed `state OK (61 tasks)`.
  - `state`: all five `check-jsonschema` commands from `ci.yml` passed (workspace, 61 tasks,
    projects, roadmap, 94 ledger entries).
  - `portal`: `npm ci`, `npm run lint`, `npm test` (42 tests) and `npm run build` passed.

**Why warn, not ok**

- **33 of the 50 first-parent commits on `main` never had a `ci` run on `main` itself.** This
  includes the current HEAD `020690f` (#150). Bot merges (`github-actions[bot]`) start no `push`
  run, and `strict_required_status_checks_policy` is `false`, so the merged result is never
  re-tested. The local run above covers HEAD only.
- **`automerge.yml` runs started by a `check_run` event have ended in `startup_failure` since
  4 Dec, and still do.** That is 62 of the last 100 `automerge` runs, for example
  [49244236974](https://github.com/MinBitOrg/minbit/actions/runs/49244236974) today at 08:27 UTC.
  Its `pull_request_target` runs succeed. No required check is red, but the Actions tab for
  `main` is mostly red, and late AI reviews do not trigger auto-merge (the digest lists this under
  "Blocked by a shared cause").
- The `pages` dispatch on 13 Dec at 20:27 UTC failed
  ([49159711282](https://github.com/MinBitOrg/minbit/actions/runs/49159711282)). It is not a
  required check, and the next run succeeded.

## 2. Heartbeat runs unattended 22 Nov – 13 Dec 2026 with a daily digest: [fail]

**Validated: ledger.** Sources are `state/ledger/2026-11.jsonl` (22 lines), `2026-12.jsonl`
(8 lines) and `state/ledger/2026-12/*.json` (64 files), 94 entries in total. The folder
`state/ledger/2026-11/` does not exist. Three entries exist only on unmerged branches
(MB-021 5 Dec, MB-041 13 Dec, MB-057 14 Dec). None of them falls on a day without a run.

| Day (UTC) | Entries | Outcomes |
|---|---:|---|
| 22 Nov – 3 Dec (12 days) | **0** | — |
| 4 Dec | 3 | pr_opened 3 |
| 5 Dec | 10 | pr_opened 8, blocked 2 |
| 6 Dec | 8 | blocked 8 |
| 7 Dec | 13 | pr_opened 11, blocked 1, done 1 |
| 8 Dec | 12 | pr_opened 12 |
| 9 Dec | 11 | pr_opened 11 |
| 10 Dec | 8 | pr_opened 8 |
| 11 Dec | 1 | pr_opened 1 |
| 12 Dec | **0** | — |
| 13 Dec | 5 | pr_opened 4, done 1 |
| **Total** | **71** | pr_opened 58, blocked 11, done 2; skipped 0, rate_limited 0, failed 0 |

- **13 of 22 days have no ledger entry:** 22 Nov to 3 Dec, and 12 Dec. The last entry before the
  gap is 20 Nov 18:20 UTC ("WIP 5/5, no new task"). The next is 4 Dec 14:46 UTC.
- **Nothing on GitHub during the long gap either.** No PR was opened between #30 (20 Nov) and #31
  (4 Dec). No workflow run of any kind ran between 21 Nov and 4 Dec 14:34 UTC (the 14:34 run was
  the `push` from the maintainer's merge of #30). No issue or review comment was posted.
- **12 Dec:** the last entry is 11 Dec 06:19 UTC and the next is 13 Dec 14:26 UTC, about 56 hours
  apart. The only GitHub activity in between was the maintainer's merges of #118, #136 and #137
  and a comment.
- **5 Dec 18:19 → 7 Dec 06:18:** 11 consecutive runs ended `blocked`. Each said the heartbeat was
  idle because #40 was waiting on a maintainer-only thread. The runs resumed after the maintainer
  merged #40 (7 Dec 06:55 UTC).
- **Scheduled task:** "MinBit heartbeat" (`trig_017jHP1rHEEGJPBkf3HVRezj`) was created on 16 Nov,
  is enabled, and runs at `17 7-21/2 * * *` Europe/Brussels. It was last updated on 8 Dec, which
  matches a prompt change. Its last run (today 08:17 UTC) succeeded.

**Validated: digest.** [Issue #15](https://github.com/MinBitOrg/minbit/issues/15) is open, and its
body holds only today's digest ("Mon 14 Dec 2026 (09:20 CET)"). Each run overwrites the body, and
the REST API has no edit history: `issues/15/timeline` and `issues/15/events` return no `edited`
events (only 18 `cross-referenced`, 2 `referenced` and 1 `labeled`; checked 14 Dec). The GraphQL `userContentEdits` call is not available in this
environment. **So none of the 22 digest dates could be verified.** In the ledger, only the
6 Dec 08:18 UTC entry mentions a digest ("Digest refreshed").

**Hypotheses (not verified)**

- No digest was posted from 22 Nov to 3 Dec or on 12 Dec, because no other heartbeat activity is
  visible on those days. You can check this from the "edited" menu on #15 in the GitHub UI.
- On 22 Nov – 3 Dec the heartbeat did not run, or its runs failed before they wrote anything. In
  that period, idle runs still recorded a ledger entry (20 Nov 18:20 and 5–7 Dec), so silent idle
  runs are unlikely. The first scheduled run after the gap (4 Dec 16:20 UTC) came about 2 hours
  after the maintainer merged #30 and gave his decision on #19 (4 Dec 14:33–14:46 UTC). **Whether a human restarted it is unknown.** The
  scheduled task's run history (Claude app → scheduled tasks → MinBit heartbeat) would show it.
- On 11 Dec the WIP limit is a likely reason for silence after 10:11 UTC. Five agent PRs were open
  (#118, #136, #137, #138, #139), and since 8 Dec the scheduled task's own prompt (step 7) tells
  idle runs not to record anything. That does not explain 12 Dec 13:03 UTC → 13 Dec 14:20 UTC,
  when only #138 and #139 were open.
- No run needed a human restart in the scheduler sense, but runs did need a human to unblock them:
  acting on #30 and #19 (4 Dec), resolving #40 (7 Dec) and merging #136/#137 (12 Dec).

## 3. Every task is in state/ and validated in CI, every run is derived from the ledger, and every decision has an ADR in docs/adr/: [warn]

**Tasks: validated, ok**

- `state/tasks/` holds 61 files: 52 `done`, 8 `queued` and 1 `in_review`. All 18 tasks with
  `milestone: mvp-genesis` (MB-001 to MB-017 and MB-019) are `done` and link a PR, and each of
  those PRs is merged.
- In CI, the `state` job schema-checks every task file and blocks a PR that deletes a task file.
  The `rust` job runs `minbit validate` (`ci.yml` line 28) for references and dependency cycles.

**Runs from the ledger: validated, partly**

- `minbit usage` and the site's runs picture (MB-031) read only the ledger. Usage for the last
  7 days: 46 runs, pr_opened 44, done 2, all `claude-opus-5-5`.
- 80 of 83 merged PRs change a ledger file. The 3 that do not are #13 (15 Nov, before the window),
  #27 (licence fix, run recorded in other entries) and **#139** (Codex compatibility, 11 Dec,
  auto-merged with no task and no ledger entry).
- **Gap:** since 8 Dec, the scheduled task's prompt (step 7) tells idle runs not to commit
  anything, so the ledger does not record them. The ledger also has no field that separates
  heartbeat runs from maintainer-started sessions. For example, the 4 Dec 14:46 and 7 Dec
  06:53–10:26 UTC entries are off-schedule. So the ledger shows the work done, not every run.

**Decisions with an ADR: validated, partly**

- The ADR files in [docs/adr/](../adr/README.md) are 0002, 0003, 0010, 0014 and 0016 (accepted),
  0012 and 0018 (accepted, made during the window), and 0005 and 0019 (proposed).
- **5 ADRs that the index lists as accepted have no file:** 0001 (name and layout), 0004 (agent
  runtimes), 0006 (repo topology), 0008 (LLM access and cost) and 0009 (observability). The index
  says they "will be written up by agents (planner tasks)", but no task in `state/tasks/` does
  that. Five more are `open` with no file (0007, 0011, 0013, 0015, 0017). Those are undecided, so
  they are not a gap for this item.
- *Hypothesis:* some maintainer decisions made during the window exist only in PR comments or
  state, not in an ADR. Examples are "continue on milestone live" (#40, recorded in
  `workspace.yaml`) and "reviewer verdict as a MinBit App check, option (b)" (#118).

---

## Gaps and suggested follow-up tasks

These are suggestions only. No task files were created.

1. **Find out why the heartbeat was silent from 22 Nov to 3 Dec and on 12 Dec.** Check the
   scheduled task's run history, then record the cause in a short postmortem
   (`docs/reviews/`). *researcher*
2. **Record every run, idle ones included.** For example, write a `skipped`/`blocked` ledger entry
   on the next PR the run opens, or a `runs` line in the digest. This replaces step 7's "record
   nothing". Changes the scheduled task's prompt and possibly the ledger format:
   `needs-human:schema`. *planner*
3. **Mark who started a run.** Add an optional ledger field `trigger: heartbeat|maintainer|check-in`.
   `needs-human:schema`. *builder*
4. **Keep digest history.** Post each digest as a comment on #15, or commit it to
   `docs/digests/YYYY-MM-DD.md`, so that "daily" can be checked later. *builder*
5. **Write ADR files for 0001, 0004, 0006, 0008 and 0009** from the kickoff decisions. *planner*
6. **Fix the `automerge.yml` `check_run` startup_failure**, which has continued since 4 Dec.
   `needs-human:security`. *builder*
7. **Re-test `main` after bot merges.** Dispatch `ci.yml` on `main` the way `pages.yml` already is,
   or set `strict_required_status_checks_policy: true`. The ruleset change is maintainer-only:
   `needs-human:security`. *builder*
8. **Require a task id or a ledger entry for agent PRs**, so that a PR like #139 cannot auto-merge
   unrecorded. *builder*

## Decisions for you

- **Sign-off.** Item 2 is not met as written: 13 of 22 days had no run, and no digest date can be
  verified. You can do one of these:
  - (a) Accept `mvp-genesis` as done with the gaps listed above. The roadmap already says `done`,
    so nothing changes.
  - (b) Set the milestone back to `active` and re-run an unattended period.
  - (c) Reword the definition of done to what was achieved.

  This PR changes no state, because the roadmap was already `done` before this review.
- **Heartbeat run history.** Only you can see whether a human restarted the heartbeat around
  4 Dec.
