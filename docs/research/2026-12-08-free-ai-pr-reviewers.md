# Free AI PR reviewers for public repositories

**Task:** MB-027 · **Role:** researcher · **Date:** 2026-12-08 · **Re-check by:** 2027-03-08
(free tiers change often; re-run this note quarterly or when a reviewer's quota starts blocking PRs)

## Answer

CodeRabbit and Sourcery are the only free reviewers **installed** today. One more is eligible at
our 0 stars but not installed: **Gemini Code Assist for GitHub** (free, no star threshold, public
and private repos), worth connecting. Greptile and Qodo have free open-source programs but need
50 and 200 stars respectively. Copilot code review is not free. Recommendation: the maintainer installs Gemini Code
Assist on `MinBitOrg/minbit` as an **advisory** third reviewer; making it merge-gate evidence is a
separate `needs-human:security` change to `automerge.yml` (MB-028 allowlist).

## Our eligibility facts (validated, `gh api repos/MinBitOrg/minbit`, 2026-12-08)

Public repository, organization owner, licence `AGPL-3.0` (OSI-approved), **0 stars**.

## Comparison

| Reviewer | Free for us? | Limits (as published) | Eligibility | Source |
|---|---|---|---|---|
| CodeRabbit (in use) | Yes, OSS plan | PR reviews 1-10 per developer per hour, scaled by star count; 100-300 files per review; repos under 10 stars may need a manual `@coderabbitai review` | Public repos | [plans](https://docs.coderabbit.ai/management/plans) |
| Sourcery (in use) | Yes, Open Source plan | 10,000 lines per developer per month; 150,000 diff characters per PR; 250,000 diff characters per developer per rolling 7 days (re-reviews count 1/10); review skipped, never blocking, when over | Public repos | [plans](https://docs.sourcery.ai/admin/plans/) |
| Gemini Code Assist for GitHub | **Yes** (consumer version, public preview) | No review-specific limit stated in the announcement; quota page not reachable from this run (see hypotheses) | Personal Gmail account; public and private repos | [Google blog, 2025-02-25](https://blog.google/technology/developers/gemini-code-assist-free/) |
| cubic | Partly | Public repos on the free plan use a separate "public fair-use allowance", size not published | Any repo | [subscription](https://docs.cubic.dev/account/subscription.md) |
| Greptile | Not yet | No caps stated for qualifying repos | Public GitHub/GitLab, **50+ stars**, OSI licence, non-commercial community project; application form | [open source](https://www.greptile.com/open-source) |
| Qodo (Qodo Merge) | Not yet | No quota stated; Rules and PR History are paid only | Public GitHub repo, **200+ stars** (or an org repo with 200+), actively maintained | [open-source program](https://docs.qodo.ai/open-source-program) |
| GitHub Copilot code review | **No** | Billed per review in AI credits; repo owners can enable automatic review | Paid Copilot plans only; "Copilot Free … does not include Copilot code review" | [GitHub docs](https://docs.github.com/en/copilot/concepts/agents/code-review) |

## Validated vs hypotheses

**Validated** (read on the vendor's own page this run): every row's eligibility and limits above,
and our repo's star count and licence.

**Hypotheses** (not checked first-hand):
- Gemini Code Assist's consumer GitHub app has a daily per-repo PR-review quota; Google's quota
  page ([quotas](https://developers.google.com/gemini-code-assist/resources/quotas)) redirected to a
  host this unattended run could not fetch. Check it before relying on Gemini as merge evidence.
- Gemini reviews automatically when a PR opens and can be re-triggered with `/gemini review`;
  repo style rules go in `.gemini/styleguide.md` (the style file is in the announcement; the
  trigger command is from memory of the docs).
- Gemini's check-run / review signature would need its own exact-match entry in the MB-028
  allowlist; we have not seen one of its reviews yet.

## Proposal

1. **(Maintainer, settings)** Install the Gemini Code Assist GitHub app on `MinBitOrg/minbit`
   only. Installing a third-party app is maintainer-only; no agent change is needed to start.
2. **(Agent, after a week of data)** If Gemini reviews reliably, queue a task to add its completed
   review to the `automerge.yml` evidence allowlist and to the [docs/ci.md](../ci.md) reviewer
   table. That task is `needs-human:security` (merge gate).
3. **(Later)** Apply to Greptile when the repo reaches 50 stars, and to Qodo at 200 stars.

No dependency, secret or workflow was added by this note.
