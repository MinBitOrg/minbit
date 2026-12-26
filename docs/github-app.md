# MinBit GitHub App (MB-041)

**Status:** workflow side ready, waiting for the one-time setup below (maintainer only).
**Decision:** option (b) on [#118](https://github.com/MinBitOrg/minbit/pull/118): one MinBit App,
no second App; `minbit-review` stays advisory ([proposal](proposals/2026-12-09-reviewer-identity.md)).

## Why

- **Merges start `push` workflows.** Today `automerge.yml` enables auto-merge with `GITHUB_TOKEN`, so
  the merge is `github-actions[bot]`'s and GitHub starts no `push` run: `pages.yml` does not deploy
  and every heartbeat has to dispatch it by hand. A merge made with an App token does start them.
- **Agent posts are not the maintainer's.** Agents comment, review and push as `maurobdata` today.
  That part is a follow-up (MB-063), not this change.

## What changes now (this PR)

`automerge.yml` (`decide` job) mints an installation token **only when the repository variable
`MINBIT_APP_ID` is set**, inline with `openssl` and `curl` (no third-party action sees the key). The
token is limited to this repository and to `contents` + `pull_requests` write, whatever else the
App may hold, and is used for one call: enabling auto-merge.
Reading the PR, copying labels and revoking auto-merge keep `GITHUB_TOKEN`. Without the variable the
step is skipped and behaviour is exactly as before. If the variable is set but minting fails (empty
or wrong key, App not installed), the step logs a warning and the decision runs with `GITHUB_TOKEN`
as before, so it still revokes auto-merge where it must; that merge then starts no `push` runs.

Nothing changes in the ruleset: `automerge-gate` is still the check from GitHub Actions (`15368`).

## One-time setup (maintainer)

1. **Create the App** under the `MinBitOrg` organisation: Settings → Developer settings →
   GitHub Apps → New GitHub App. Name e.g. `minbit-agent`. No webhook (untick *Active*), no callback
   URL. *Where can this GitHub App be installed?* → **Only on this account**.
2. **Repository permissions** (least for this step; MB-059 and MB-063 will need the last two):

   | Permission | Access | Needed by |
   |---|---|---|
   | Contents | Read and write | enabling auto-merge (the merge itself) |
   | Pull requests | Read and write | enabling auto-merge |
   | Metadata | Read | always (mandatory) |
   | Checks | Read and write | MB-059 (`minbit-review` check run), later |
   | Issues | Read and write | MB-063 (comments, digest), later |

3. **Install it** on `MinBitOrg/minbit` only (*Only select repositories*).
4. **Generate a private key** (App page → *Private keys*). Store it as the repository **secret**
   `MINBIT_APP_PRIVATE_KEY` (the whole `.pem`), then delete the downloaded file.
5. Store the App ID (App page, *About*) as the repository **variable** `MINBIT_APP_ID`. Set it
   last: it is the switch that turns the token step on.
6. **Bypass lists:** do not add the App to any ruleset bypass list. It must pass the same checks
   as everyone else.

## How to check it worked

*Hypothesis until the first merge after setup:* the next auto-merged agent PR shows the App (not
`github-actions[bot]`) as the merger, and a `pages` run with event `push` starts on that `main`
commit. If so, the heartbeat's manual `pages.yml` dispatch becomes a no-op (it only dispatches when no
run exists for the `main` commit) and can be removed in a later PR.

## Limits

- **Identity, not trust** (from the proposal): the App key gives a separate GitHub identity, not an
  independent reviewer. CodeRabbit and Sourcery stay the review evidence for auto-merge.
- No new dependency: the runner's own `openssl`, `curl` and `jq` mint the token.
- Until a merge has been seen to start `push` runs, the site and heartbeat docs still describe
  `GITHUB_TOKEN` merges (manual `pages.yml` dispatch); they are updated once that is verified.
- To switch the App off: delete the variable `MINBIT_APP_ID`. To revoke it: uninstall the App or
  delete its key.
