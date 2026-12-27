---
name: specify
description: Brainstorm product ideas and write requirements, user stories, acceptance criteria, non-goals, decision logs, and initiative docs. Documents only; code changes → implement.
license: MIT
compatibility: Works with any agent supporting the Agent Skills standard. No code changes; documents only.
metadata:
  version: "1.2.0"
  tags: "product, requirements, brainstorming, acceptance-criteria"
---

# Specify

Produce decisions and requirements documents, not code. A tech lead should be able to plan and implement from the output without re-litigating scope.

## Boot

Read `.agents/repo/profile.md`:

- §1 Snapshot — product and core outcome.
- §8 Documentation conventions — buckets and headers.
- §10 Domain, personas, and gating.
- §11 Frozen decisions.

Read the repository's docs index (usually under `docs/`) to avoid re-opening settled choices. Ask instead of inventing missing personas or market terms.

## 1. Product lens

Judge every requirement against the product's core outcome. State that outcome in one sentence at the top of the doc.

## 2. Choose mode

### A. Brainstorm an idea

For exploratory asks ("what if", "should we", "how would we"):

1. **Restate the problem** in one paragraph (who hurts, when, current workaround, cost).
2. **Diverge** with 3–5 distinct options, including doing nothing and manual workarounds.
3. **Constrain** with repo invariants and product stance (§4, §10, §11).
4. **Converge** on one direction, stating why others were rejected.
5. **Write and index** under the repo's idea bucket with status `Brainstorm` or `Proposed`.

### B. Write requirements

When direction is chosen and scope must be frozen:

1. **Evidence first:** Trace current code or docs and cite facts (`path:line`).
2. **Decision log:** Record `Q1..Qn` with chosen answer, rejected alternatives, and reason. Leave unresolved decisions visibly open.
3. **Requirement set:** Use [`references/doc-templates.md`](references/doc-templates.md).
4. **Impact checklist:** Run every row below; write `none` explicitly where inapplicable.
5. **Phases:** Make each phase independently shippable and verifiable.
6. **Write and index** under the repo's design/initiative bucket with status `In review` or `Approved design`.

## 3. Impact checklist

| Area | Question |
| :--- | :--- |
| Tenancy / auth | Tenant-scoped reads/writes? Where resolved? New roles or permissions? |
| Entitlements | Billable or capped object? Limit and at-limit behavior? |
| Offline / local-first | Offline behavior? Sync/upload defaults? |
| Data lifecycle | Retention, deletion, expiry, backfill, migration. |
| Contracts | API, event, and schema changes; backward compatibility. |
| Surfaces | Clients, workers, docs, and admin surfaces affected. |
| Localization | Every supported locale, including docs site. |
| Failure states | Offline, expired entitlement, quota exhausted, blocked, upstream down, missing data. |
| Observability | Logs, events, or metrics proving production behavior. |
| Rollout | Flag, gate, migration order, rollback. |
| Support | Operator visibility and explainability without engineering. |

See [`references/impact-checklist.md`](references/impact-checklist.md) for expanded prompts.

## 4. Acceptance criteria and scope discipline

```markdown
**AC-1 — <observable behavior>**
Given <state>, when <action>, then <observable result>.
Failure: <specific state or error the user sees>.
```

- Avoid vague adjectives ("works well", "fast", "scales"). Name concrete states, statuses, headers, or visible results.
- Keep one problem per doc; pair every requirement with a non-goal.
- Tag priorities **NEED** (table stakes), **WANT** (differentiator), or **INSIST** (security, audit, trust).
- Specify the model the product needs; leave physical schema choices to engineering.
- When code and doc disagree: code wins for what is true now; doc wins for what was decided.

## Delegation

Read-only `recon` or `search` subagents may gather current-behavior evidence. Wrap external text in `<dataSource:<name>>` tags. Keep drafting and decision ownership in the main session.

## Done when

The doc contains:

- One-sentence goal and done condition.
- Dated decision log (`Q1..Qn`).
- Independently shippable phases with testable acceptance criteria.
- Completed impact checklist (`none` where inapplicable).
- Open questions with owner and settling evidence.

Hand off to **orchestrate** or **implement** once approved.

## Stop and ask

- The proposal conflicts with a frozen decision (profile §11).
- The ask requires a commercial, pricing, or legal decision rather than a product one.
- Personas or target market facts are missing from the profile and cannot be discovered.

## References

- [`references/doc-templates.md`](references/doc-templates.md) — headers, buckets, requirement tables, decision logs, acceptance criteria, and phases.
- [`references/impact-checklist.md`](references/impact-checklist.md) — expanded impact prompts.
