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
| `automerge-gate` | [`automerge.yml`](../.github/workflows/automerge.yml) | Passes once the label decision for the current head is made; blocks merging while it is pending | — |

Each check is pinned to its app (`integration_id`: GitHub Actions `15368`, CodeRabbit `347564`), so a
status with the same name posted by anything else does not satisfy it.

## Other rules on `main`

- No deletion, no force-push (non-fast-forward).
- PR required; review threads must be resolved; stale approvals are dismissed on push.

## Auto-merge

`automerge.yml` enables squash auto-merge only for same-repo, non-draft `agent/*` PRs **without** a
`needs-human:*` label, and only if `main` requires `automerge-gate`. GitHub then merges once every
check above is green. Labeled PRs wait for the maintainer (see [CLAUDE.md §3](../CLAUDE.md)).

## AI reviewers

| Reviewer | Plan | Role |
|---|---|---|
| CodeRabbit | free OSS (about 1 PR review per hour at our star count; every push counts) | required check `CodeRabbit`. A rate-limited review **passes** the check, so the PR is not reviewed |
| Sourcery | free Open Source plan (public repos; 250k diff characters per developer per 7 days) | advisory second reviewer, not a required check |

A green `CodeRabbit` check therefore means "CodeRabbit ran or was rate-limited", not "reviewed". Sourcery
coverage shows only in its own `Sourcery review` check and comments. Until MB-028 lands, an unlabelled
agent PR can auto-merge with no AI review when CodeRabbit is rate-limited.

Both are advisory for correctness (CLAUDE.md precedence: maintainer > ADRs/CLAUDE.md > CI > MinBit
reviewer > AI reviewers). Backup and monitoring work: MB-024 to MB-027 in `state/tasks/`.

## Changing CI

Adding, renaming or removing a CI job means updating this table **and** the ruleset; a required
check that never reports blocks every PR. Changes to the merge gate itself are `needs-human:security`.
