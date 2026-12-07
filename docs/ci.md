# CI and required checks

`main` only accepts changes through a PR that passes the checks below. They are enforced by the
ruleset in [`.github/rulesets/main.json`](../.github/rulesets/main.json) (the repo file is the source
of truth; an admin applies it, see [genesis step 3](../genesis/README.md#steps)).

## Required checks

| Check | Source | What it runs | Reproduce locally |
|---|---|---|---|
| `rust` | [`ci.yml`](../.github/workflows/ci.yml) (GitHub Actions) | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` | same commands in `core/` |
| `state` | `ci.yml` | `check-jsonschema` of `state/workspace.yaml`, `state/projects.yaml`, `state/roadmap.yaml` and every `state/tasks/*.yaml` against `state/schema/`; every `state/ledger/*.jsonl` line and `state/ledger/*/*.json` file is validated against the ledger entry schema | `pip install check-jsonschema`, then the commands in the `state` job |
| `portal` | `ci.yml` | `npm ci`, `npm run lint`, `npm test` (`vitest run`), `npm run build` | `npm ci && npm run lint && npm test && npm run build` in `portal/` |
| `CodeRabbit` | CodeRabbit app | Reports on every PR. **Passes even when rate-limited ("Review rate limited"), so green does not guarantee a review**; see [AI reviewers](#ai-reviewers) | — |
| `automerge-gate` | [`automerge.yml`](../.github/workflows/automerge.yml) | Passes once the label and AI-review decision for the current head is made; blocks merging while it is pending | — |

Each check is pinned to its app (`integration_id`: GitHub Actions `15368`, CodeRabbit `347564`), so a
status with the same name posted by anything else does not satisfy it.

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
3. target a `main` that requires `automerge-gate`.

GitHub then merges once every check above is green. Labeled PRs wait for the maintainer (see
[CLAUDE.md §3](../CLAUDE.md)).

Without review evidence the gate still passes, so a human can merge, but auto-merge stays off.
The decision runs again when a reviewer check completes on the PR's current head (`check_run`
event), so a PR auto-merges as soon as a late review lands. *Not yet verified:* GitHub may not start
workflows for `check_run` events on heads that also have Actions checks; if so, a late review only
counts at the PR's next event. Auto-merge is bound to the reviewed commit (`--match-head-commit`).
After a new push, the new head needs its own review. If no reviewer ever finishes (for example CodeRabbit stays rate-limited and Sourcery
is out of quota), the PR waits; comment `@coderabbitai review` later or merge it yourself.

## AI reviewers

| Reviewer | Plan | Role |
|---|---|---|
| CodeRabbit | free OSS (about 1 PR review per hour at our star count; every push counts) | required check `CodeRabbit`. A rate-limited review **passes** the check, so the PR is not reviewed |
| Sourcery | free Open Source plan (public repos; 250k diff characters per developer per 7 days) | advisory second reviewer, not a required check |

A green `CodeRabbit` check therefore means "CodeRabbit ran or was rate-limited", not "reviewed". Sourcery
coverage shows only in its own `Sourcery review` check and comments. Since MB-028, auto-merge needs a
real review from one of them (see [Auto-merge](#auto-merge)); the required check alone is not enough.

Both are advisory for correctness (CLAUDE.md precedence: maintainer > ADRs/CLAUDE.md > CI > MinBit
reviewer > AI reviewers). Backup and monitoring work: MB-024 to MB-027 in `state/tasks/`.

## Changing CI

Adding, renaming or removing a CI job means updating this table **and** the ruleset; a required
check that never reports blocks every PR. Changes to the merge gate itself are `needs-human:security`.
