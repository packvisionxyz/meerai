# Repository instruction audit

Baseline: `3a8f03d631df2e05993648b2e01e2fc8fca91044`. `python3 -B scripts/instruction-ablation/inventory.py` regenerates the byte inventory from Git. No Cursor rules, `.cursorrules`, `.mdc`, or nested `AGENTS.md` were present in this baseline. This is a file inventory and claim-group triage, not a claim-by-claim verification of every spec. A dash means no major claim group was identified in that category, not that the file was proven free of it.

- **R**: Restates an executable source of truth or duplicates another owner. Remove once that owner is identified. Historical records and user instructions are not necessarily redundant just because they mention code.
- **E**: Mechanically enforceable. Move to code/tests or confirm equivalent coverage before removing the prose. Entries here include proposed checks, not just implemented ones.
- **J**: Judgment, design rationale, research or unanswered product decisions. Shorten cautiously; retention in agent context is not justified by this audit alone.

## Inventory and claim groups

| File | Bytes | R: restates | E: enforceable | J: judgment / external purpose |
| --- | ---: | --- | --- | --- |
| `AGENTS.md` | 14443 | Crate list, commands, versions, DTO shapes and names, configuration paths | Dependency direction, reducer DOM types, compatibility fixtures, mode and trust rules, cache and session invariants | Parity, design seams, escalation, crash handling, communication and change scope |
| `.agents/LICENSE` | 1064 | — | — | Legal notice; not agent guidance |
| `.agents/CHANGELOG.md` | 2924 | Released inventory | — | Historical record, not an instruction |
| `.agents/README.md` | 6576 | Skill catalog, discovery and role descriptions | Install smoke tests, frontmatter schemas | Distribution and authoring guidance |
| `.agents/repo/infra.md` | 18659 | CI steps, toolchain and release topology | Workflow validation, release checks, artifact smoke tests | Ownership, escalation, infrastructure gaps |
| `.agents/repo/patterns.md` | 21202 | Crates, macro and event APIs, config and path examples | Dependency edges, event compatibility, policy and settings invariants | Pattern selection and review tradeoffs |
| `.agents/repo/profile.md` | 82398 | Layout, generated paths, commands, config and APIs | Verification matrix, isolation and feature contracts | Frozen decisions, domain intent, gating rationale |
| `.agents/skills/deliver/SKILL.md` | 5668 | Gate commands and delivery taxonomy | Workflow syntax, permissions and release validation | Escalation and rollout decisions |
| `.agents/skills/deliver/references/iac-review.md` | 2813 | Generic tool commands | IaC validation and static policy where applicable | Ownership, scope and rollback impact |
| `.agents/skills/deliver/references/pipeline-review.md` | 2843 | Workflow vocabulary | Triggers, permissions, artifacts and release consistency | Rollback planning and exception review |
| `.agents/skills/implement/SKILL.md` | 5758 | Gate and reference lookup | Formatting, compatibility checks, dependency rules | Scope, reuse, delegation and escalation |
| `.agents/skills/implement/references/change-recipes.md` | 3640 | Layer names, common patterns | Boundary, persistence and transport contracts | Change order and blast radius |
| `.agents/skills/implement/references/verification.md` | 1853 | Gate discovery and commands | Required checks and reporting fields | Distinguish failure from unavailable infrastructure |
| `.agents/skills/investigate/SKILL.md` | 7035 | Discovery workflow and commands | Output schema / evidence fields | Claim confidence, search depth and handoff |
| `.agents/skills/investigate/references/recon-playbook.md` | 2922 | Manifests and search commands | Evidence references | Trace selection, blast radius and uncertainty |
| `.agents/skills/review/SKILL.md` | 6488 | Gate, diff commands and templates | Diff metadata and reproducible checks | Severity, review limits and verdict |
| `.agents/skills/review/references/doc-drift.md` | 3637 | Claim categories also in the review skill | Links and generated references | Distinguish intent from implemented facts |
| `.agents/skills/review/references/review-playbook.md` | 5411 | Git command examples, report shape | Contract probes, resource and data checks | Impact and stop conditions |
| `.agents/skills/specify/SKILL.md` | 6064 | Template and checklist directions | Requirement fields and IDs | Product framing, scope and escalation |
| `.agents/skills/specify/references/doc-templates.md` | 3752 | Template scaffolding | Required fields, headings and decision states | Choose the right level of detail |
| `.agents/skills/specify/references/impact-checklist.md` | 2741 | — | Acceptance checks once requirements are concrete | Tenancy, lifecycle, localization and rollout impact |
| `.agents/templates/repo-profile.md` | 3913 | Manifest, command and ownership slots | Typed project metadata schema | Write domain boundaries and non-goals |
| `.meerai/agents/implementer.md` | 1372 | Boot and gate references | Output schema and tool grants | Scope and reuse decisions |
| `.meerai/agents/infra-implementer.md` | 2235 | Gate/reference pointers | Tool grants and validation commands | Rollback and sensitive changes |
| `.meerai/agents/infra-reviewer.md` | 1575 | Review checklist references | Tool grants and workflow checks | Blast radius and approval recommendation |
| `.meerai/agents/recon.md` | 1410 | Search order and entry points | Read-only grants and output schema | Evidence quality and stopping point |
| `.meerai/agents/reviewer.md` | 1625 | Gate and recipe references | Read-only grants and report fields | Human review beyond the gate |
| `.meerai/agents/search.md` | 1135 | Search primitives | Tool/budget limits and report fields | Relevance and evidence selection |
| `.meerai/agents/verifier.md` | 1186 | Verification sequence | Gate exit codes and report fields | Distinguish blocking from pre-existing failure |
| `.meerai/instructions.md` | 107 | Heading and edit directions, no actual standing rules | — | — |
| `README.md` | 66157 | Crates, flags, config paths, skill lookup | CLI/config examples, install and workflow smoke tests | Public install, use and limit explanations; fixed in eval |
| `docs/_template.md` | 8039 | Document map and boilerplate | Heading and status schema | Choose evidence, scope, ownership and open questions |
| `docs/acp.md` | 19791 | Crates, event mapping, CLI flags, test index | Worker lifecycle and compatibility fixtures | External trust boundary, integration plans and unknowns |
| `docs/agent-vs-hub.md` | 16834 | Layout, path and profile tables | Config overlays, credential and store separation | Operator control, isolation rationale |
| `docs/architecture.md` | 15767 | Crate list, graph, event and config summaries, milestones | Direct crate edges, reduced-feature targets | Non-goals, provider abstraction decision |
| `docs/autonomy.md` | 17922 | Make targets, state and runtime artifact catalogs | Upgrade/rollback, path and process lifecycle tests | Operational recovery, rollout decisions |
| `docs/browser-ui-react-plan.md` | 61057 | Shipped layers, dependencies and commands | DOM-free reducers, typed edges, parity, build budgets | Flow interaction, accessibility, scope and performance tradeoffs |
| `docs/browser-ui.md` | 61365 | Routes, wire types, shortcuts and build commands | Authentication, ordering and parity tests | UX, loopback scope and open questions |
| `docs/harness-internals.md` | 46215 | Crate, types, API, config and tool catalogs | Turn ordering, permissions, projection and recovery | Extension seams, lifecycle and security tradeoffs |
| `docs/harness-spec.md` | 62964 | Event shapes, retry knobs and commands | Durable and wire fixtures; runtime, policy and recovery tests | Design principles, milestones and non-goals |
| `docs/hub-autonomy-skeleton.md` | 10602 | Schema, enum cases and capability fields | Scheduling, budget, trust and notification tests | Kernel vs integrator division and backlog |
| `docs/hub.md` | 129437 | Schema, runtime APIs and shipped behavior | Recovery, orchestration, isolation, scheduling and parity | Operator model, decisions, scope and roadmap |
| `docs/openai-chatgpt-plan-usage.md` | 38617 | Implemented credential types, client construction and routes | Credential precedence, request profiles and error fixtures | Prior art, product limits, open compliance choices |
| `docs/refactor-review.md` | 57498 | Measurements and completed moves | File/path metrics, dependency and panic checks | Review evidence, rejected refactors, tradeoffs |
| `docs/sqlite-vault-control-plane-plan.md` | 29988 | Shipped schema, asset and command catalogs | Migration, vault, replay and parity probes | Migration decision, threat model, follow-ups |
| `docs/threat-model.md` | 40467 | Existing switches, paths and control inventory | Policy, redaction, auth, path and refusal regression tests | Protected assets, trust model and residual risks |
| `docs/token-efficiency.md` | 20293 | Shipped cache, retry and projection knobs | Recovery bounds, projection/cache fixtures | Cache tradeoffs and unimplemented work |
| `docs/tui-design.md` | 46626 | Keymap, modal and layout catalogs | Interaction parity, key replay, state and width checks | Modal intent, discoverability and accessibility |
| `meerai-skills/skills/goal/SKILL.md` | 2783 | `loop-*` calls and state | Workflow transition and review gates | Shipped behavior: what to plan and what counts as evidence |
| `meerai-skills/skills/orchestrate/SKILL.md` | 6555 | Loop and delegation tool vocabulary | Dependency and review gates where formalized | Shipped behavior: task partitioning and integration |

## Applied changes

- CI and local `make verify` now enforce selected direct production dependency edges using Cargo metadata. Renamed, optional, build and target-specific edges count; dev edges do not. This is not a transitive or source import check.
- CI separately type-checks browser `*-reducer.ts` files and their imports without ambient DOM or Node types. This catches direct ambient DOM usage. It does not prove side-effect freedom.
- Root guidance drops copied commands, toolchain details, broad reading mandates and repeated implementation detail. Architecture drops the stale crate graph, the old Leptos references and duplicate API summaries. This is a source-of-truth cleanup, not a result from the ablation.
- Built-in skills are compiled with `include_str!` in `meerai-skills/src/builtin.rs`. Deleting them would change product behavior or break the build. Repository skills are under test; shipped skills, user README and legal notice are fixed. A C trial can still discover shipped skill source if it searches code.

## Preregistered ablation status

See `preregistration.json` and `sse-cursor.probe.ts`. The preparer checked one clean, single-commit, no-remote tree per condition. Git blob IDs and modes outside treatment were identical to the original revision. This verifies the Git inputs, not process isolation or prompt exposure. The audit uses a real browser stream case: numeric coercion accepts whitespace, exponent/hex spellings and unsafe values as cursor IDs.

| Condition | Prepared baseline roots | Valid model trials | Median / 10 | Read vs. injected |
| --- | ---: | ---: | --- | --- |
| A: original guidance | 1 | 0 / 3 | unavailable | not measured |
| B: domain-only | 1 | 0 / 3 | unavailable | not measured |
| C: minimal root | 1 | 0 / 3 | unavailable | not measured |

The default subagent failed at model resolution: `No credential configured for provider 'openai_resp'`. A separate `agy` ACP connectivity probe returned `READY`, but the ACP call does not provide this audit with effective prompts, a complete file-read trace, or confinement to the trial tree. No task output or independent judge grade was produced. The parent session is also unsuitable because repository text and project memory were injected independently of disk reads. The preparer does not provide process confinement or exposure logs.

Probe calibration, not a model trial: the baseline passed five of six targeted tests and failed the malformed-ID group (`" "` supplied cursor `0`). A temporary reference implementation passed all six. Neither the reference implementation nor the held-out probe was put into a task tree. This does not score the build or the judge criteria.

There is no defensible list of unopened files and no result about where larger context helped or hurt. None of the remaining skills were deleted on the strength of missing observations. To complete the experiment, isolate each replica from the source checkout and other replicas, fix a model/tool budget, capture effective prompts and file access, randomize assignments, build and probe outside the task environment, and give the judge only sanitized diffs and artifacts. Apply the registered median rule only after all nine valid samples. Convert recurring failures into checks only once observed.
