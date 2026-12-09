# Free AI PR reviewers for public repositories

**Task:** MB-027 · **Role:** researcher · **Date:** 2026-12-08 · **Re-check by:** 2027-03-08
(free tiers change often; re-run this note quarterly or when a reviewer's quota starts blocking PRs)

## Answer

**No new free reviewer to connect today.** CodeRabbit and Sourcery remain the only free AI
reviewers usable at our 0 stars, and both are already installed. Gemini Code Assist's free
(consumer) GitHub app, the obvious candidate, was retired in 2026: new installs stopped on
2026-06-18 and it stopped reviewing on 2026-07-17. Greptile and Qodo have free open-source
programs but need 50 and 200 stars respectively. Copilot code review is not free. cubic offers
an unpublished "public fair-use allowance" and is the only open lead.

## Our eligibility facts (validated, `gh api repos/MinBitOrg/minbit`, 2026-12-08)

Public repository, organization owner, licence `AGPL-3.0` (OSI-approved), **0 stars**.

## Comparison

| Reviewer | Free for us? | Limits (as published) | Eligibility | Source |
|---|---|---|---|---|
| CodeRabbit (in use) | Yes, OSS plan | PR reviews 1-10 per developer per hour, scaled by star count; 100-300 files per review; repos under 10 stars may need a manual `@coderabbitai review` | Public repos | [plans](https://docs.coderabbit.ai/management/plans) |
| Sourcery (in use) | Yes, Open Source plan | 10,000 lines per developer per month; 150,000 diff characters per PR; 250,000 diff characters per developer per rolling 7 days (re-reviews count 1/10); review skipped, never blocking, when over | Public repos | [plans](https://docs.sourcery.ai/admin/plans/) |
| Gemini Code Assist for GitHub (consumer) | **No, retired** | Deprecated 2026-06-18 (no new installs), shut down 2026-07-17 (no reviews). The paid enterprise version is unaffected | Was free with a personal Gmail account | [sunset notice](https://developers.google.com/gemini-code-assist/docs/deprecations/consumer-code-review) |
| cubic | Partly | Public repos on the free plan use a separate "public fair-use allowance", size not published | Any repo | [subscription](https://docs.cubic.dev/account/subscription.md) |
| Greptile | Not yet | No caps stated for qualifying repos | Public GitHub/GitLab, **50+ stars**, OSI licence, non-commercial community project; application form | [open source](https://www.greptile.com/open-source) |
| Qodo (Qodo Merge) | Not yet | No quota stated; Rules and PR History are paid only | Public GitHub repo, **200+ stars** (or an org repo with 200+), actively maintained | [open-source program](https://docs.qodo.ai/open-source-program) |
| GitHub Copilot code review | **No** | Billed per review in AI credits; repo owners can enable automatic review | Paid Copilot plans only; "Copilot Free … does not include Copilot code review" | [GitHub docs](https://docs.github.com/en/copilot/concepts/agents/code-review) |

## Validated vs hypotheses

**Validated** (read on the vendor's own page this run): every row's eligibility and limits above,
and our repo's star count and licence.

**Hypotheses** (not checked first-hand):
- cubic's public fair-use allowance may be enough for our PR volume (24 PRs opened in the last 7 days, per the 8 Dec digest);
  the size is not published, so only a trial would tell.

**Correction (review on #109):** a first draft of this note recommended installing Gemini, based on
Google's 2025 launch post. CodeRabbit pointed out the 2026 sunset, confirmed on Google's own
notice. Lesson for the re-check: look for a vendor's deprecation page, not only its launch post.

## Proposal

1. **Nothing to install now.** Keep CodeRabbit (required) + Sourcery (advisory) + the MinBit
   fallback reviewer (MB-026).
2. **(Maintainer, optional)** If CodeRabbit rate limits keep blocking merges, a cubic trial is the
   only free lead left; installing a third-party app is maintainer-only, and counting its reviews
   as merge evidence would be a separate `needs-human:security` change to `automerge.yml`.
3. **(Later)** Apply to Greptile when the repo reaches 50 stars, and to Qodo at 200 stars.

No dependency, secret or workflow was added by this note.
