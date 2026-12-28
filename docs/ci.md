# CI and required checks

`main` only accepts changes through a PR that passes the checks below. They are enforced by the
ruleset in [`.github/rulesets/main.json`](../.github/rulesets/main.json) (the repo file is the source
of truth; an admin applies it, see [genesis step 3](../genesis/README.md#steps)).

## Required checks

| Check | Source | What it runs | Reproduce locally |
|---|---|---|---|
| `rust` | [`ci.yml`](../.github/workflows/ci.yml) (GitHub Actions) | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` | same commands in `core/` |
| `state` | `ci.yml` | `check-jsonschema` of `state/workspace.yaml`, `state/projects.yaml`, `state/roadmap.yaml` and every `state/tasks/*.yaml` against `state/schema/`; every `state/ledger/*.jsonl` line and `state/ledger/*/*.json` file is validated against the ledger entry schema; on a PR, fails if a `state/tasks/` file is deleted or renamed (cancel the task instead, MB-039), and fails an `agent/*` PR unless its branch is `agent/MB-NNN-*` for an existing task or a known run kind (`plan`, `site-audit`, `site-refresh-queue`, `lifecycle`, `genesis`) **and** it adds a `state/ledger/YYYY-MM/*.json` file without deleting or renaming one (MB-078, [`scripts/check-agent-pr.py`](../scripts/check-agent-pr.py)) | `pip install check-jsonschema`, then the commands in the `state` job; `git diff --no-renames --diff-filter=D --name-only main -- state/tasks/` must print nothing; `git diff --no-renames --name-status -z main \| python3 scripts/check-agent-pr.py --branch "$(git branch --show-current)"` |
| `portal` | `ci.yml` | `npm ci`, `npm run lint`, `npm test` (`vitest run`), `npm run build` | `npm ci && npm run lint && npm test && npm run build` in `portal/` |
| `CodeRabbit` | CodeRabbit app | Reports on every PR. **Passes even when rate-limited ("Review rate limited"), so green does not guarantee a review**; see [AI reviewers](#ai-reviewers) | — |
| `automerge-gate` | [`automerge.yml`](../.github/workflows/automerge.yml) | Passes once the label and AI-review decision for the current head is made; blocks merging while it is pending | — |

Each check is pinned to its app (`integration_id`: GitHub Actions `15368`, CodeRabbit `347564`), so a
status with the same name posted by anything else does not satisfy it.

`ci.yml` also runs on every push to `main` and on `workflow_dispatch`. A bot merge by
`automerge.yml` starts no `push` run, so each heartbeat dispatches `ci.yml` on `main` when no run
exists for the current `main` commit and reports a failed one in the digest (MB-077,
[heartbeat step 3](../genesis/heartbeat-prompt.md)). The alternative, requiring PR branches to be
up to date before merging (`strict_required_status_checks_policy: true` in the ruleset), is a
maintainer-only ruleset change and is not applied.

## Other rules on `main`

- No deletion, no force-push (non-fast-forward).
- PR required; review threads must be resolved; stale approvals are dismissed on push.

## Auto-merge

`automerge.yml` enables squash auto-merge only for same-repo, non-draft `agent/*` PRs that:

1. carry **no** `needs-human:*` label;
2. were **actually reviewed by an AI** on their current head commit (MB-028, fails closed):
   the `CodeRabbit` check (app `347564`) concluded `success` with the summary
   "Result: Success - Review completed", or the `Sourcery review` check (app `48477`) concluded
   `success` with "Sourcery completed the review …". Only these exact completed-review summaries
   count: a rate-limited CodeRabbit run (`neutral`), a skipped or pending run, or Copilot does not;
3. change none of the [ADR-0018](adr/0018-site-change-approval.md) paths (MB-036): `brand/**`,
   `site/styles.css`, `site/main.js`, `site/assets/**`, `.github/workflows/pages.yml`, the site
   generator `core/src/site.rs` or `state/roadmap.yaml` (old or new path of a rename). Such a PR
   counts as labelled `needs-human:release` whatever its labels say, and so does a PR whose file
   list is incomplete (over GitHub's 3000-file cap); if the file list cannot be
   read, the gate fails closed;
4. target a `main` that requires `automerge-gate`.

GitHub then merges once every check above is green. Labeled PRs wait for the maintainer (see
[CLAUDE.md §3](../CLAUDE.md)).

Without review evidence the gate still passes, so a human can merge, but auto-merge stays off.
The decision runs again when a reviewer check completes on the PR's current head (`check_run`
event), so a PR auto-merges as soon as a late review lands. *Not yet verified:* GitHub may not start
workflows for `check_run` events on heads that also have Actions checks; if so, a late review only
counts at the PR's next event. Auto-merge is bound to the reviewed commit (`--match-head-commit`).
After a new push, the new head needs its own review. If no reviewer ever finishes (for example CodeRabbit stays rate-limited and Sourcery
is out of quota), the PR waits; comment `@coderabbitai review` later or merge it yourself.

Gate hygiene (MB-040):

- **Task labels.** A ready PR from a branch `agent/MB-NNN-*` gets every `needs-human:*` label
  that `state/tasks/MB-NNN.yaml` lists on `main` or on the PR head, even when the agent forgot to
  copy it; auto-merge is then disabled. Any whole `needs-human:<a-z0-9->` name is copied, and
  only by a run for the PR's current head. If the task file
  cannot be read (anything but "not found"), the gate fails closed. Draft PRs get the labels
  when they are marked ready.
- **Superseded gates.** Each run marks older `automerge-gate` checks that are still
  `in_progress` on the same head as `cancelled` ("Superseded"); the newest gate decides. This is
  best effort: if it fails, the older check stays as it was and the new run continues. A run
  whose gate was superseded leaves it alone when it finishes.

## AI reviewers

| Reviewer | Plan | Role |
|---|---|---|
| CodeRabbit | free OSS (about 1 PR review per hour at our star count; every push counts) | required check `CodeRabbit`. A rate-limited review **passes** the check, so the PR is not reviewed |
| Sourcery | free Open Source plan (public repos; 250k diff characters per developer per 7 days) | advisory second reviewer, not a required check |
| MinBit reviewer (fallback, MB-026) | the heartbeat's own Claude subscription (no extra secret or workflow) | The heartbeat run plays [`roles/reviewer.md`](../roles/reviewer.md) on an agent PR whose current head has no completed CodeRabbit or Sourcery review: at most one per run, one comment per head commit (`<!-- minbit-review sha=… -->`). Advisory, **not** merge-gate evidence. See [heartbeat step 2](../genesis/heartbeat-prompt.md) |

To save CodeRabbit's quota, [`.coderabbit.yaml`](../.coderabbit.yaml) (MB-024) leaves
`state/ledger/**` out of its reviews and skips drafts. A PR that only touches ledger files ends
with "Skipped - No files to review": the check concludes `skipped`, which passes the required
check, but it is not review evidence, so such a PR auto-merges only after a Sourcery review. Task
files (`state/tasks/**`) are always reviewed, because they steer agents. Mixed PRs are reviewed
without the ledger files. Don't add title-keyword or
username skips: CodeRabbit skips those silently and may post no check at all, which would block
the PR.

A green `CodeRabbit` check therefore means "CodeRabbit ran or was rate-limited", not "reviewed". Sourcery
coverage shows only in its own `Sourcery review` check and comments. Since MB-028, auto-merge needs a
real review from one of them (see [Auto-merge](#auto-merge)); the required check alone is not enough.

Both are advisory for correctness (CLAUDE.md precedence: maintainer > ADRs/CLAUDE.md > CI > MinBit
reviewer > AI reviewers). Backup and monitoring work: MB-024 to MB-027 in `state/tasks/`.

## Changing CI

Adding, renaming or removing a CI job means updating this table **and** the ruleset; a required
check that never reports blocks every PR. Changes to the merge gate itself are `needs-human:security`.

## Proposed: make the site check required (MB-032)

**Status: proposed, not applied.** The `check` job in [`pages.yml`](../.github/workflows/pages.yml)
runs `scripts/check-site.py` (and its tests) on every PR, with no path filter, so it always reports.
Today it is advisory: a PR that renames a file the explainer cites, or lets the site's colours,
logos or the six labels drift from `brand/` and `state/workspace.yaml`, can still merge.

Proposal for the maintainer (it changes the ruleset, so only you can apply it):

1. Rename the job from `check` to `site`, so the required context is unambiguous, and change
   `deploy`'s `needs: check` to `needs: site` in the same edit.
2. Add `{"context": "site", "integration_id": 15368}` to `.github/rulesets/main.json` and add a
   `site` row to the table above, in one `needs-human:security` PR; then re-apply the ruleset.

Cost: none (standard-library Python, a few seconds). Risk: a PR touching nothing on the site can
fail if `main` already drifted; fix `main` first, which is the point of the check.
