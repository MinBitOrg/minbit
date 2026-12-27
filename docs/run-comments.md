# Run comments: counting runs that open no PR (MB-090)

**Why.** A run that opens no PR (idle, `skipped` because the workspace is paused, `rate_limited`)
cannot get its ledger entry onto `main`: agents never push to `main`, and an idle run must not
open a PR just to record itself. Without another record, `minbit usage` and the ADR-0016 upgrade
trigger (more than 5 heartbeats stopped by limits in a week) under-count exactly the runs they
are meant to catch.

**What.** Such a run posts **one** comment on the digest issue (#15, this repository) instead of
pushing. The comment carries the run's ledger entry. `minbit usage` and `minbit digest` read those
comments from a file (`--runs`) and count them with the ledger.

## Format

The first line is machine-readable; the second is for people:

```
<!-- minbit-run {"ts":"2026-12-27T15:20:00+01:00","task":"heartbeat","session":"https://claude.ai/code/session_…","outcome":"done","summary":"Heartbeat idle: nothing to integrate, WIP limit reached","model":"claude-opus-5-5","usage_estimate":"low"} -->
Run `heartbeat` · done · Heartbeat idle: nothing to integrate, WIP limit reached
```

- The JSON is a ledger entry ([`state/schema/ledger-entry.schema.json`](../state/schema/ledger-entry.schema.json)),
  compact, on one line, with `session` **required**: it is the stable run id (the session URL, as
  for `minbit ledger --session`).
- `<` and `>` inside strings are written `\u003c` / `\u003e`, so a summary cannot end the HTML
  comment early. `minbit run-comment` does this; do not write the line by hand.
- Task: `heartbeat` for an idle run; the task id when a task run was stopped (e.g. `rate_limited`
  while working on MB-NNN). Outcomes are the ledger's (`done` for an idle run, `skipped`,
  `rate_limited`, `blocked`, …); on the command line they are spelled `--outcome done`,
  `skipped`, `rate-limited`, `blocked`.

## Writing (one comment per run)

```bash
minbit run-comment --task heartbeat --outcome done --summary "Heartbeat idle: …" \
  --session "$SESSION_URL" --model <model id> --usage-estimate low > run-comment.md
scripts/post-run-comment.sh "$SESSION_URL" run-comment.md
```

`post-run-comment.sh` posts at most once per run id: it skips the post only when
`minbit run-posted` finds a comment for this session that `usage`/`digest --runs` would count
(the same parser and checks), and if the lookup fails it posts nothing and exits non-zero. Two overlapping attempts can still both post; readers count one.
`minbit run-comment` refuses `pr_opened`: a run that opened a PR is not a run comment.

A run that opens a PR records its ledger entry on its branch as before and posts **no** run
comment. If both happen anyway, the ledger wins (below).

## Reading

```bash
scripts/run-comments.sh <since> > runs.json      # #15's comments updated since <since>, every page
minbit usage --runs runs.json                    # last 7 days, ledger + run comments
minbit digest --since <last digest> --runs runs.json [--merged merged.json]
```

Readers count a comment only when:

- it contains the marker `<!-- minbit-run ` followed by a valid ledger entry and `-->`;
- its author is the repository's `OWNER`, a `MEMBER` or a `COLLABORATOR` (anyone can comment on a
  public issue);
- the entry has a non-empty `session`, an RFC 3339 `ts` and an outcome other than `pr_opened`;
- the comment body is at most 16 KiB. `scripts/run-comments.sh` reads only issue #15 of this
  repository and refuses more than 2,000 comments in the window, so a flood fails loudly.

Deduplication is by run id: a retried post is counted once, and a run whose id is already the
`session` of a ledger entry is not counted again. `minbit` prints on stderr how many comments were
added, already in the ledger, duplicate or ignored.

The upgrade-trigger window is 7 days, so fetch comments from **the earlier** of 7 days ago and the
last digest time. A run's own comment is posted at its end (after its digest), so it shows in the
next digest, like a ledger entry that reaches `main` later.
