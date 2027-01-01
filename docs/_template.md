# Document Standard and Template

Meta document defining structure, status labels, ownership, and writing rules for `docs/`.

## 1. Writing rules

1. **Two states only:** mark every capability **Implemented** or **Planned**; split partial work explicitly. Never describe a plan in present tense.
2. **Verify before writing:** check Implemented claims against code and cite the owning crate/module (e.g. `meerai-session/src/projection.rs`). Do not cite unopened files or unrun checks.
3. **Description before detail:** lead with 1–2 sentences stating what it does and why, then defaults, limits, and edge cases.
4. **No stale history:** keep delivery narratives, old test counts, and superseded designs out of body text. Milestones belong in [harness-spec.md](harness-spec.md).
5. **One source of truth:** document each fact in depth in its owning doc (§4) and link from elsewhere.
6. **Explicit limits:** state non-guarantees for security-relevant or best-effort mechanisms. Never call hooks, definitions, or ACP a security boundary.
7. **Stable vocabulary:** `Toolset`, `EffectClass`, `SessionEvent`, `AgentEvent`, `AgentCommand`, `ApprovalMode` (`plan | ask | auto`), `ExecutionWorld`, turn, step, item, projection, spill, compaction, rewind, grant; runtime tool names (`code-read_file`, `subagent-run`, `acp-run`, `question-ask`).
8. **Actionable Planned items:** state what it is, why, and what gates it (no unbacked dates/promises).
9. **Relative links:** siblings as `name.md`, repo files as `../path`; all links must resolve.
10. **Status header:** record verification date in the header table (§3) and update on code-driven revisions.

## 2. Status labels

| Label | Meaning |
| --- | --- |
| Implemented | In the tree and verified against code |
| Implemented (v1) | In the tree with documented limits |
| Planned | Not built; design intent only |
| Operational | Built, inactive until operator configures it |

Avoid `landed`, `shipped`, `target`, `current`, or `future` in prose (`harness-spec.md` milestone table may use `landed`/`backlog`).

## 3. Template

Copy below this line; remove unused optional sections and keep section order.

---

# <Title>

<One sentence: what this document covers.>

| | |
| --- | --- |
| **Status** | Verified against the tree on YYYY-MM-DD |
| **Audience** | <users, contributors, operators, security reviewers> |
| **Scope** | <crates, surfaces, behaviors> |
| **Related** | [harness-spec.md](harness-spec.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

<2–5 sentences: purpose and fit. Link owning docs for depth.>

## 2. Implemented

### 2.1 <Capability>

<What/why, then behavior, defaults, limits. Cite owning module once.>

## 3. Planned

| Item | Description | Gate |
| --- | --- | --- |
| <name> | <what and why> | <dependency, milestone, or decision> |

## 4. Reference <optional>

<Lookup tables: protocols, keybindings, config fields, events, exit codes.>

## 5. Invariants <optional>

<Design invariants (one bullet each + reason). Agent rules live in ../AGENTS.md.>

## 6. Open questions <optional>

| # | Question | What settles it |
| --- | --- | --- |
| 1 | <question> | <experiment, decision, or measurement> |

---

## 4. Document ownership map

| Document | Owns |
| --- | --- |
| [harness-spec.md](harness-spec.md) | Product behavior, session log, item protocol, turn loop, context, permissions, safety nets, agents/skills/subagents, retrieval, token efficiency, prompt registry, milestones, decisions |
| [architecture.md](architecture.md) | Crate layout, dependency direction, build surfaces, design boundaries |
| [harness-internals.md](harness-internals.md) | Macro conventions, config mechanics, loop internals, traps/invariants, security posture summary |
| [tui-design.md](tui-design.md) | TUI layout, modes, keybindings, overlays, rendering invariants, planned UX |
| [design-tokens.md](design-tokens.md) | Cross-platform tokens, typography, radii, elevation, component parity |
| [desktop-and-remote-access.md](desktop-and-remote-access.md) | Daemon lifecycle, HTTP/SSE API contract, `meerai-protocol`, single-operator remote URL / CF Access, Flutter desktop shell, archived React/Wasm SPA record |
| [hub.md](hub.md) | Hub engine (data model, daemon, inbox, budgets, org, `hub-*` toolset, autonomy kernel, delegation hardening, UI revamp, Flutter v2 plan, Agent/Hub profile split, phases) |
| [hub-connectors.md](hub-connectors.md) | Generic connector primitive (`.meerai/connectors/*.yml`, `hub_v1`, HTTP adapter, trust, `hub-connector_*`) |
| [studio.md](studio.md) | Studio (`RuntimeProfile::Studio`, v26, blueprints, governance, `StudioToolset`, threads, Director, Constitution, checkpoints/worktrees, evals, workers/ACP pinning, history retention, multi-repo research, Split Chat-and-Stage UI) |
| [studio-multimodal-verification.md](studio-multimodal-verification.md) | Studio RITL verification pipeline (pixel/mesh/audio/shader oracles, contact sheets, diff heatmaps, spectrograms, inline `ToolRun::with_images` tools, planned `ToolAudio`/evidence gate) |
| [acp.md](acp.md) | ACP protocol, `agy` client, `acp-run`, trust boundary, planned presets/M14 |
| [threat-model.md](threat-model.md) | Assets, trust boundaries, untrusted inputs, controls, SQLite vault/control plane, native LLM proxy/VPN, residual risks |
| [_template.md](_template.md) | Document standard, status labels, ownership map, and rewrite checklist |

Cross-cutting owners: milestones (M1–M14) → `harness-spec.md`; security guarantees/risks → `threat-model.md`; keybindings/TUI invariants → `tui-design.md`; agent working rules → `../AGENTS.md`.

## 5. Rewrite checklist

- [ ] Header table present with verified date.
- [ ] Capabilities strictly split into Implemented vs Planned.
- [ ] Implemented claims verified against code; no contradictions with other docs/README.
- [ ] Best-effort mechanisms state non-guarantees.
- [ ] Relative links resolve; duplicated depth replaced by links; history trimmed.
