---
name: implement
description: Implement features, bug fixes, endpoints, migrations, commands, routes, queries, or UI components in any layer. Codebase questions → investigate; CI/IaC → deliver; PR/diff review → review.
license: MIT
compatibility: Works with any agent supporting the Agent Skills standard. Subagent delegation is optional; run inline when the harness has no subagents.
metadata:
  version: "1.3.0"
  tags: "implementation, backend, frontend, testing"
---

# Implement

Write the smallest correct change that satisfies the request in the layer that owns it.

## Boot

Read `.agents/repo/profile.md` first:

- §3 Commands — what to run.
- §4 Invariants — what must not break.
- §5 Patterns — canonical implementations to mirror.
- §6 Generated paths — regenerate, never hand-edit.
- §7 Verification — area gates.

If the profile is missing, derive those facts from the nearest rules file, manifests, and CI before editing.

## 1. Non-negotiables

1. Read the owning rules before editing.
2. Reuse existing helpers, patterns, and queries; duplicate once before generalizing.
3. Regenerate generated or vendored output; never hand-edit it.
4. Keep every changed line tied to the task. Skip opportunistic refactors and reformatting.
5. Prove completion with real command output, not a claim.

## 2. Frame the change

- State the done condition and the command or observation that proves it.
- Identify the owning module and whether a shared contract changes (schema, API, event, IPC, config).
- Search for existing implementations and callers (blast radius: mirrors, tests, config, docs).
- Ask only when two interpretations produce materially different work; otherwise state assumptions and proceed.

## 3. Choose the recipe

| Change | Reference |
| :--- | :--- |
| Transport endpoint, validation, auth wiring | [`references/change-recipes.md`](references/change-recipes.md) § Transport |
| Business rule, state machine, transaction | § Domain |
| Schema, migration, query, generated data layer | § Persistence |
| Background worker, queue consumer, subprocess | § Background |
| Client cache, route loader, local state | § Client data |
| Component, form, styling, copy, accessibility | § UI |
| Configuration, feature flag, env var | § Configuration |

Mirror the canonical sibling listed in profile §5.

## 4. Contract first

When a change crosses a boundary, land the layers in order:

1. Schema, proto, message, event, or IPC shape.
2. Regenerated derived code.
3. Server or producer.
4. Clients and consumers.
5. Tests at each level.

Never renumber or retype an existing contract field; mark removals deprecated or reserved. Never edit a committed migration.

## Delegation

Work inline for small changes. Split multi-area changes by **disjoint file sets**:

| Situation | Pattern |
| :--- | :--- |
| One file or one layer | Inline |
| Two disjoint areas | Parallel `implementer` subagents |
| Contract + server + client | Contract first, then sequential implementers |
| Multiple writes finished | One `verifier` subagent after all writes stop |

Rules: one writer per file/contract/generated output; wrap external text in `<dataSource:<name>>` tags; run the gate yourself before reporting; never delegate commits, pushes, deploys, or destructive git commands.

## 5. Verify and report

Run the narrowest check first, then the area gate from profile §7. See [`references/verification.md`](references/verification.md). Report command, exit status, and failing text verbatim; never skip, weaken, or delete a check to pass.

## Done when

- [ ] Owning rules followed without widening them.
- [ ] Existing pattern reused; no speculative abstraction.
- [ ] Generated files untouched except via regeneration.
- [ ] Required tests added for changed behavior.
- [ ] User-facing strings localized and new UI accessible with stable test hooks (where applicable).
- [ ] Cleanup added for new effects, loops, sockets, processes, and subscriptions.
- [ ] Errors mapped and wrapped; no raw internal cause on the wire.
- [ ] Area gate passes with real output reported.
- [ ] Diff contains only task-related edits.

## Stop and ask

- The change alters a frozen decision (profile §11) or shared trust boundary.
- The change touches production infra, secrets, or deploy pipelines (hand off to **deliver**).
- Two packages disagree on a shared contract with no canonical owner.
- A pre-existing failure blocks verification (report it instead of masking it).

## References

- [`references/change-recipes.md`](references/change-recipes.md) — per-layer implementation checks.
- [`references/verification.md`](references/verification.md) — finding and reporting the real gate.
- [`implementer`](../../../.meerai/agents/implementer.md) — bounded implementation subagent.
- [`verifier`](../../../.meerai/agents/verifier.md) — post-change verification subagent.
