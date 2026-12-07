# 0018 — Which site changes need the maintainer

**Status:** accepted (2026-12-07, maintainer, in session; merging the PR that adds this file confirms it). MB-035.

## Context

The explainer at <https://minbitorg.github.io/minbit/> is public. Until now every change to `site/`
carried `needs-human:release` ([site/README.md](../../site/README.md)), so every refresh waited
for the maintainer. The sync plan (MB-029..033) keeps the page true by generating parts of it from
`state/` and by small refresh tasks after merges. If each of those waits for the maintainer, the
page goes stale whenever the maintainer is away, which is the opposite of the plan.

ADR-0010 reserves `needs-human:release` for "tags, releases, public announcements, outbound
actions". A factual refresh of a claim already on the page is none of those; a new promise, a new
section or a new look is closer to an announcement.

## Decision

A change to what the public page shows merges like any agent PR (CI, AI review, no label) when it
is one of these:

| Merges without the maintainer | Why it is safe |
|---|---|
| Content `minbit site` generates from `state/` at deploy time, except roadmap claims (below) | The generator is reviewed code, and `state/` only changes through gated PRs |
| A factual refresh of an existing claim after a merged PR (`site: refresh after #N`) or a finding of the weekly audit | Same claim, new facts; every changed sentence keeps its `src:` link |
| Wording, typo and accessibility fixes in `site/index.html` that do not change meaning | No new claim |

It carries `needs-human:release` when it does any of these:

- adds a section, or a claim the page did not make before about direction, roadmap, dates, plans,
  costs, licence, contributing or third parties;
- removes or weakens a caveat (for example turns `[todo]` or "planned" into "live" without a
  merged PR or a `state/` change that shows it);
- adds or materially changes a roadmap claim the page shows: a milestone, a date or a definition
  of done in `state/roadmap.yaml` (a milestone's status moving on as its tasks finish is not new);
- changes the look: `site/styles.css`, `site/main.js`, `site/assets/`, pictures, `brand/`;
- changes the generator's code or what it outputs (new blocks or pictures; MB-029 and MB-031 in
  their first versions), or how the page is deployed (`pages.yml`, which is also
  `needs-human:security`).

The path rule wins: a meaning-neutral fix (accessibility included) to `site/styles.css`,
`site/main.js`, `site/assets/` or `brand/` still carries the label.

When unsure, label: ADR-0010's rule that over-escalating is cheap still holds.

Enforcement, in order:

1. **Task labels.** Planners put `needs-human:release` on tasks that fall in the second list.
2. **Reviewer checklist.** The reviewer classifies every diff to `site/`, `brand/`, the site
   generator, `pages.yml` or `state/roadmap.yaml` against this ADR and adds the label when needed
   (`roles/reviewer.md`, checklist item 3). The PR template asks the author the same question.
3. **Mechanical backstop** (MB-036, planned, **not in place yet**): the automerge gate will treat a PR that touches `brand/**`,
   `site/styles.css`, `site/main.js`, `site/assets/**`, `.github/workflows/pages.yml`, the site
   generator's source or `state/roadmap.yaml` as labelled, whatever its labels say. Until MB-036 merges, `automerge.yml`
   reads only labels, so items 1 and 2 are the only control for these paths.
   `site/index.html` is deliberately not on this list: it carries the factual refreshes this ADR
   lets merge, so a new claim there is caught by the reviewer, not by a path rule.

## Consequences

- `pages.yml` may redeploy on every push to `main` and daily (MB-030): generated content needs no
  approval. MB-030 itself still needs the maintainer, because it changes a workflow.
- Refresh tasks from MB-033, and weekly-audit findings that are factual refreshes or
  meaning-neutral fixes, carry no label and merge on their own. An audit finding that changes a
  picture, the look or a claim is labelled like any other change in the second list.
- Residual risk, accepted: a new claim in `site/index.html` that both its author and the reviewer
  miss can merge and publish. The maintainer still sees every change, because each merged PR is in
  the daily digest, and any deploy can be undone by reverting its commit.
- This replaces the interim rule in `site/README.md` (every `site/` change labelled until MB-035
  was decided).
- Revisit at the `open-up` milestone, when outside contributors join (as ADR-0010 says).
