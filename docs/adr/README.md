# Architecture Decision Records

Format: `NNNN-short-title.md`, sections **Status · Context · Decision · Consequences**.
Status is one of `proposed`, `accepted`, `superseded by NNNN`, `rejected`.
Agents may only create `proposed` ADRs; the maintainer accepts them.

| # | Title | Status |
|---|---|---|
| 0001 | [Name and repo layout: MinBit monorepo](0001-name-and-repo-layout.md) | accepted |
| 0002 | [Core language: Rust](0002-core-language-rust.md) | accepted |
| 0003 | [Hosting: Phase A, Claude-native](0003-hosting-phase-a-claude-native.md) | accepted |
| 0004 | [Agent runtimes](0004-agent-runtimes.md) | accepted (Phase A) |
| 0005 | [Orchestration and durable state beyond Phase A](0005-orchestration-and-durable-state.md) | proposed (MB-011) |
| 0006 | [Repo topology and promotion](0006-repo-topology-and-promotion.md) | accepted (Phase A) |
| 0007 | Isolation model | open |
| 0008 | [LLM access and cost control](0008-llm-access-and-cost-control.md) | accepted (Phase A) |
| 0009 | [Observability](0009-observability.md) | accepted (Phase A) |
| 0010 | [Human-in-the-loop policy](0010-human-in-the-loop-policy.md) | accepted |
| 0011 | Secrets and identity | open |
| 0012 | [World model representation](0012-world-model-representation.md) | accepted (MB-012, #19) |
| 0013 | Licensing policy for rewrites and reverse engineering | open |
| 0014 | [Project licence: AGPL-3.0-or-later](0014-licence-agpl.md) | accepted |
| 0015 | Portal backend and AI gateway | open |
| 0016 | [Subscription usage policy](0016-subscription-usage-policy.md) | accepted |
| 0017 | Environment factory (IaC) | open |
| 0018 | [Which site changes need the maintainer](0018-site-change-approval.md) | accepted (MB-035) |
| 0019 | [A product role that proposes roadmap items](0019-product-role.md) | proposed (MB-020) |

Decisions marked accepted without a file yet are summarised in the kickoff doc and will be written
up by agents as `docs/adr/` files (planner tasks).
