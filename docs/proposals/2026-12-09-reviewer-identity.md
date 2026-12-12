# Reviewer identity: how the MinBit reviewer gets a verdict GitHub can enforce (MB-038)

**Date:** 2026-12-09 · **Role:** planner · **Status:** proposed, waiting for the maintainer ·
**Source:** [reviewer v1, proposal 1](../reviews/2026-11-17-reviewer-v1.md) · **Builds on:** MB-041 (MinBit GitHub App)

## Outcome

Recommended: **(b) one MinBit GitHub App** (the one MB-041 already plans), and the reviewer posts its
verdict as a **`minbit-review` check run** created with that App's token, not as a GitHub approval.
The check stays **advisory** (not auto-merge evidence) unless the maintainer says otherwise (question 2):
the session that writes the code would hold the key that passes it. Making it a required check is a
later, separate ruleset change by the maintainer. Queued as **MB-059**, which starts only after this
proposal is merged, i.e. after the maintainer has answered.

## Problem (validated on `main`, 2026-12-09)

- The reviewer runs as `maurobdata`, the same account that opens agent PRs, so GitHub refuses its
  `APPROVE` / `REQUEST_CHANGES`; it posts comment reviews only.
- `.github/rulesets/main.json` requires 0 approvals. Required checks are `rust`, `state`, `portal`,
  `automerge-gate` (GitHub Actions) and `CodeRabbit`. Nothing the MinBit reviewer says can block a merge
  except an unresolved thread or draft status.
- `automerge.yml` treats the MinBit fallback review as advisory (MB-028): only CodeRabbit or Sourcery
  evidence enables auto-merge. On 9 Dec CodeRabbit was rate-limited on #116 and #117.

## Options

| | What | Setup for the maintainer | Self-review problem | Can be enforced |
|---|---|---|---|---|
| **(a)** | Two Apps: `minbit-agent` writes (MB-041), `minbit-reviewer` reviews and approves | Create 2 Apps, store 2 private keys | Avoided: the PR author (agent App) is not the reviewer | Ruleset: 1 approval |
| **(b)** ✅ | One App (MB-041); verdict is a `minbit-review` check run | Nothing beyond MB-041 | Not relevant: a check run is not a review | Ruleset: required check pinned to the App's integration id |
| **(c)** | No App; a workflow turns the `<!-- minbit-review sha=… -->` comment into a check run with `GITHUB_TOKEN` | None | Same account as today | Required check from GitHub Actions, but anyone able to post as `maurobdata` can write the marker |

**Why (b):** one App and one secret (MB-041 needs them anyway), and a check run is easy to read on a
phone and to pin to one integration id in the ruleset. **(a)** gives real approvals but doubles setup
for little gain, since a required check blocks a merge just like a required approval.

**Hypothesis (not tested):** GitHub refuses an approval from the App that opened the PR, so if MB-041
moves PR authoring to the App, (b) with "approvals" instead of checks would not work. That is a
second reason to use a check run.

## Limits, said plainly

- **Identity, not trust.** In (a) and (b) the App key sits in the same heartbeat session that writes
  the code. The reviewer becomes a separate *GitHub identity*, not an independent check: a bad run could
  write code and pass its own review. CodeRabbit and Sourcery stay the independent reviewers.
- **Throughput.** The fallback review runs at most once per heartbeat run (every 2 h). Requiring
  `minbit-review` on every PR would make that the merge bottleneck. Hence: advisory first,
  evidence or required only when the maintainer chooses.

## Plan

| Task | Role | Labels | What |
|---|---|---|---|
| MB-041 (existing) | builder | `needs-human:security` | MinBit App: the maintainer creates it, agents use its token |
| **MB-059** (new, after MB-038 and MB-041) | builder | `needs-human:security` | Reviewer posts `minbit-review` (success / failure + summary) with the App token, updating one check run per head so only the latest verdict for a head exists. Advisory by default. Only if the maintainer answers "yes" to question 2: `automerge.yml` counts the latest `minbit-review` on the head as evidence when its app id is the MinBit App's, and its `check_run` filter includes that app id so a late verdict re-evaluates the PR |

Making `minbit-review` a required check is a ruleset change, so maintainer-only; no task is queued for it.
Before that change, every PR the ruleset covers must get a `minbit-review` verdict: today the fallback
review skips PRs that CodeRabbit or Sourcery already reviewed, so a required check would block them.
That needs its own plan (review every PR, or post a neutral verdict when another reviewer passed).

## Questions for the maintainer

1. **(a), (b) or (c)?** Recommended: **(b)**.
2. Should a `minbit-review` success count as auto-merge evidence, given the "identity, not trust"
   limit above? Default if unanswered: **no**, MB-059 only posts the check and it stays advisory.
