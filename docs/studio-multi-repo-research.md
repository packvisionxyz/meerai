# Studio Multi-Directory & Multi-Repository Workspaces (Research & Plan)

| | |
| --- | --- |
| **Status** | Phases 1–4 Implemented (decisions D1–D4 enforced) |
| **Audience** | Maintainers of `meerai-policy`, `meerai-host`, `meerai-engine`, `meerai-store`, `meerai-studio-core`, `meerai-studio`, `meerai-protocol`, `meerai-daemon`, and `meerai-desktop` |
| **Related** | [studio.md](studio.md) · [studio-workers.md](studio-workers.md) · [threat-model.md](threat-model.md) · [../AGENTS.md](../AGENTS.md) |

## 1. Problem & Organization Use Cases

Large organizations rarely keep an entire product in one repository. Typical Studio projects span multiple dependent directories or Git repositories:

- **Product + Platform:** Web/mobile frontend (`app-web`), backend API (`svc-api`), shared SDK/contracts (`pkg-contracts`), and infra (`infra-terraform`).
- **Game + Engine / Assets:** Game client (`game-client`), shared rules or simulation package (`sim-core`), asset pipeline or design tokens (`design-tokens`), and backend matchmaker (`svc-match`).
- **Cross-Team Dependencies:** Some repositories must be **read-only references** (e.g., upstream contracts, design systems, archived reference apps) while others are **read-write targets**. Each repository has its own tickets, commits, coding standards, and `AGENTS.md`. Cross-repo features decompose into linked per-repo tickets plus an integration ticket that waits on prerequisite tickets (`depends_on`).
- **Standalone Agent Mode Parity:** Each repository should keep its own `AGENTS.md`, tests, and Git history so engineers can still open and edit any single repo independently in Agent mode (`meerai`).

## 2. Existing Foundations & Current Gaps

### Existing Building Blocks (Reuse These)

| Layer | File | What Already Exists |
| --- | --- | --- |
| Policy containment | `crates/meerai-policy/src/engine.rs:357-395` | `PolicyEngine` already stores `extra_roots: Vec<DirPermissionRule>` with per-directory `DirAccessLevel::{None, Read, ReadWrite}`, `with_extra_roots`, `with_extra_workspace_roots`, and `workspace_roots_for(action)`. |
| Engine multi-root wiring | `crates/meerai-engine/src/host.rs:780-855` | Agent mode already resolves `settings.external_dirs` into `DirPermissionRule` entries passed to `policy.with_extra_roots(...)`. |
| Studio cross-project links | `crates/meerai-store/src/migrations/v21.sql:18-27`, `crates/meerai-studio/src/links.rs:1-165` | `studio_project_links` supports read-only asset reads (`allowed_roots`, optional `pinned_sha256`) between registered Studio projects via `read_linked_asset_readonly`. |
| Host VCS primitives | `crates/meerai-host/src/{checkpoints,worktree,diff}.rs` | Pure-`git2` shadow checkpoints, isolated worktrees, 3-way file merges, and scoped in-memory index commits already accept any workspace root `&Path`. |

### Current Single-Root Gaps

| Area | File | Gap |
| --- | --- | --- |
| SQLite schema | `crates/meerai-store/src/migrations/v21.sql:1-16` | `studio_projects` stores a single `root_path TEXT NOT NULL UNIQUE`. Current schema is `v24`. |
| Session policy | `crates/meerai-host/src/session.rs:470-481` | `StudioSessionPolicy` has no `extra_roots` field, so Studio workers only inherit permissions for the primary `root_path` (plus accidental launch-dir `external_dirs` in `host.rs:835`). |
| Manifest | `crates/meerai-studio-core/src/kernel/manifest.rs:220-255` | `StudioManifest` (`studio.jsonc`) has no declaration for logical repository aliases, roles, or inter-repo dependencies. |
| Project links | `crates/meerai-studio/src/links.rs` | `studio_project_links` is strictly read-only, requires the target to already be a Studio project, and is invisible to shell/file tools, Git diffs, worktrees, checkpoints, watcher, and Desktop `Files`/`Changes`. |
| Board & ownership | `crates/meerai-studio/src/board_store.rs`, `change_requests.rs` | `owned_paths`, `base_checkpoint_id`, `head_checkpoint_id`, `worktree_path`, and `commit_sha` assume one repository root. |
| Git Changes & Watcher | `crates/meerai-studio/src/git_changes.rs:17-86`, `watcher.rs:47-80` | Both scan and commit only `project.root_path`. |
| Prompts & `AGENTS.md` | `crates/meerai-studio/src/workers.rs` | `read_workspace_agents_md` and `resolve_acp_role_prompt` read only `<root_path>/AGENTS.md`. |
| Desktop UI | `meerai-desktop/lib/features/studio/` | `Files`, `Assets`, `Git Changes`, `Board` diff dialogs, and `Project Settings` assume one flat root tree. |

## 3. Proposed Architecture & Data Model

Keep **one primary Studio project root** (holding `studio.jsonc`, `CONSTITUTION.md`, root `AGENTS.md`, `studio/plan.json`, `studio/reviews.json`) and attach additional directories/repositories as **logical mounts** (`WorkspaceRepoMount`).

### Portable vs Machine-Local Split (Preserves Git Portability)

1. **Git-tracked logical declarations in `studio.jsonc`** (no absolute host paths, no trust grants):
   ```jsonc
   "repositories": [
     {
       "alias": "api",
       "issue_key_prefix": "API",
       "role": "backend",
       "depends_on": ["contracts"],
       "default_access": "read_write",
       "verify_commands": ["cargo test"]
     },
     {
       "alias": "contracts",
       "issue_key_prefix": "CON",
       "role": "shared-schema",
       "depends_on": [],
       "default_access": "read_only"
     }
   ]
   ```
   - `alias` matches `[a-z][a-z0-9_-]{0,31}`; `"primary"` is reserved for the Studio project root.
   - `issue_key_prefix` gives each repository its own ticket prefix (e.g., `API-1`, `WEB-1`, `CON-1`) and must be unique across the project.
   - `default_access` is advisory only and **cannot** grant write access on a new machine without operator approval.

2. **Per-repo ticket ownership in `studio/plan.json`:**
   - Add `repoAlias` (default `"primary"`, omitted when `"primary"` for backward compatibility) to `StoredChangeRequest`.
   - Add `repoIssueNumbers: BTreeMap<String, u32>` to `PlanFile` for independent per-repo ticket numbering (existing `nextIssueNumber` remains the counter for `"primary"`).
   - Cross-repo dependencies use existing `depends_on` with exact ticket keys (e.g., `WEB-7` depends on `CON-3` and `API-12`).

3. **Operator-owned local bindings in SQLite (proposed migration `v25.sql`):**
   ```sql
   CREATE TABLE IF NOT EXISTS studio_project_repos (
       project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
       alias TEXT NOT NULL,
       root_path TEXT NOT NULL,
       access_mode TEXT NOT NULL,        -- 'none' | 'read_only' | 'read_write'
       is_git_repo INTEGER NOT NULL DEFAULT 0,
       default_branch TEXT,
       created_at_ms INTEGER NOT NULL,
       updated_at_ms INTEGER NOT NULL,
       PRIMARY KEY (project_id, alias)
   );
   ```
   - Absolute paths live **only** in local SQLite, never in `studio.jsonc` or `studio/plan.json`.
   - When a collaborator clones the primary repo and opens it in Studio, unbound logical aliases appear as **Unmapped repositories** — and PM feasibility checks automatically block tickets targeting unmapped aliases until the operator maps local paths.

4. **Keep `studio_project_links` separate:**
   - Leave `studio_project_links` for immutable, SHA-pinned read-only asset references between separate Studio projects.
   - Use `studio_project_repos` for working codebases/directories attached to one Studio project (whether or not those repos contain `studio.jsonc`).

## 4. Security & Trust Boundaries

Aligned with [threat-model.md](threat-model.md):

- **Operator-owned authority:** `studio.jsonc` may declare logical aliases, dependencies, and advisory `default_access`, but local SQLite `studio_project_repos.access_mode` is the sole authority for filesystem access. Repository files can only **narrow** authority (never bind arbitrary host paths or upgrade `read_only` to `read_write`).
- **Strict per-ticket write isolation (`PolicyEngine`):** Add `extra_roots: Vec<DirPermissionRule>` to `StudioSessionPolicy` (`crates/meerai-host/src/session.rs`), populated solely from `studio_project_repos` (never leaking Agent-mode `external_dirs` across profiles):
  - **Ticket execution sessions:** Only the ticket's single target repository (`repo_alias`) receives `DirAccessLevel::ReadWrite` (clamped to `DirAccessLevel::Read` for `readonly` roles such as `critic-qa` and `red-teamer`). Declared `depends_on` repos receive `DirAccessLevel::Read`. Unrelated repos are omitted (`DirAccessLevel::None`).
  - **Orchestration / Director / PM chat sessions:** Keep primary `cwd`, pass explicit mounted repo paths, and apply operator-configured access modes without bypassing role clamps.
- **Containment & sensitive-file checks:** Canonicalize every mount root on save and open, reject symlinks escaping a mount, and apply `is_sensitive_rel_path` (`.env`, private keys, credentials) identically across every mounted root.
- **External ACP workers:** Keep primary `cwd` (or target repo worktree `cwd` for single-repo execution) with explicit mount paths and clear per-repo boundary notes in the prompt. Disclose attached root paths and access modes in worker logs/UI because external ACP agents enforce their own policy and are not sandboxed by `PolicyEngine`.
- **No Hub↔Studio cross-imports:** Keep all shared root/Git plumbing inside neutral lower crates (`meerai-policy`, `meerai-host`).

## 5. Per-Repo Execution, Worktrees & Commits

### Single-Repo Ticket Model & Cross-Repo Integration
- Each ticket targets **one repository** via `repo_alias` (default `"primary"`).
- `owned_paths` globs are relative to that ticket's target repository root (no cross-repo write globs in one ticket).
- Cross-repo work is decomposed into separate, linked tickets:
  - Example: `CON-3` (update schema in `contracts`) -> `API-12` (`depends_on: ["CON-3"]`, implement endpoint in `api`) -> `WEB-7` (`depends_on: ["CON-3", "API-12"]`, integrate UI in `web`).
- Existing `unmet_cr_dependencies` blocks integration tickets until every prerequisite ticket (in any repo) reaches `applied`.

### Per-Repo Concurrency & Review Isolation
- Enforce `MAX_PARALLEL_CRS`, active worktree limits, and `In Review` queue serialization **per `repo_alias`**, so active execution or QA in `api` never stalls independent work in `web`.
- Conflict checks (`has_overlapping_owned_paths`, `has_disjoint_owned_paths`) compare tickets only within the same `repo_alias`.

### Single-Repo Worktree, Checkpoint & Commit
- Because each ticket writes to exactly one repo, existing `meerai-host::{worktree, checkpoints, diff}` primitives apply cleanly with zero cross-repo two-phase commit complexity:
  - `git_worktree`: creates one isolated worktree inside the ticket's target repository (data dir scoped by `repo_alias` + `cr_id`).
  - `checkpoint_direct`: creates base/head shadow checkpoints on the ticket's target repository.
  - **Commit:** Produces one Conventional Commit inside the target repository using that repo's ticket prefix (`<type>(<scope>): <desc> (<REPO_PREFIX>-<N>)`).
  - **Commit discovery:** `scan_workspace_ticket_commits` scans each repo independently for its own `issue_key_prefix` and attaches commit metadata to that repo's tickets.

## 6. Agent, Product Manager & Per-Repo Standards Isolation

- **Strict per-repo `AGENTS.md` and coding-standards isolation:**
  - Each repository maintains its own `AGENTS.md`, formatting rules, linters, skills, and `verify_commands`.
  - When executing a ticket targeting `repo_alias`, load **only that target repo's `AGENTS.md`** as coding standards (plus primary `CONSTITUTION.md` for shared product invariants only). Do **not** mix coding standards from unrelated repos into worker prompts.
  - Dependency repos (`depends_on`) are exposed read-only for contract/API inspection only, with explicit path boundaries in the prompt.
  - Native sessions keep primary `cwd` (or target worktree `cwd` during ticket execution) with explicit mount paths; external ACP workers receive primary `cwd` plus explicit mount paths and the target repo's full `AGENTS.md` via `resolve_acp_role_prompt`.
  - Keep standalone Agent mode working in each repo independently: every repo's `AGENTS.md` remains self-contained without requiring the Studio primary repo.
- **PM Feasibility & Requirement Check:**
  - Extend `build_project_readiness_context` with mounted repository status (`alias`, `issue_key_prefix`, `bound | unmapped`, `access_mode`, `is_git_repo`, `depends_on`, `AGENTS.md` presence).
  - When a user requests a cross-repo feature, PM decomposes it into separate per-repo tickets (each with its own `repo_alias` and prefix) plus integration tickets linked via `depends_on`.
  - Automatically flag tickets that target an **unmapped** repo alias or a repo mounted as **`read_only`** and isolate them in `blocked` status until the operator binds the directory or upgrades access mode and resolves the blocker.
- **Diff & QA review:**
  - `studio_diff_change_request` and `studio_verify_change_request` run directly against the ticket's single target repo using that repo's own `verify_commands`.

## 7. Daemon API & Desktop UI Plan

### Daemon Endpoints (Additive)
- `GET /api/studio/projects/:id/repos` — list logical manifest repos merged with local SQLite mount status.
- `PUT /api/studio/projects/:id/repos/:alias` — operator binds/updates local `root_path` and `access_mode` (canonicalizes and validates directory).
- `DELETE /api/studio/projects/:id/repos/:alias` — unbind local mount (does not delete files on disk).
- Extend existing file, Git Changes, and CR diff routes with optional `?repo=<alias>` (defaulting to `primary` for full backward compatibility).

### Desktop UI (`meerai-desktop/`)
- **Project Settings → Repositories:** Bind/unbind directories, configure per-repo `issue_key_prefix`, set `Read-only` / `Read-write` / `None`, show Git status, branch, and `AGENTS.md` detection badge, plus warning banners for unmapped manifest aliases.
- **Left Rail `Files` Explorer:** Render a collapsible root node per mounted repo when `repos.length > 0` (keep existing flat tree for single-repo projects). Show a subtle lock icon on `read_only` mounts.
- **Git `Changes` View:** Group uncommitted changes by repository with independent stage/unstage and scoped commit actions using each repo's own ticket prefix.
- **Board & Ticket Detail Dialog:** Add a **Repository** filter and per-ticket repo alias badge (color-coded with prefix key like `API-12`, `WEB-7`). Render cross-repo `depends_on` blocker badges clearly so operators can see when an integration ticket waits on another repository's ticket.

## 8. Phased Implementation Roadmap

| Phase | Scope | Exit Gate |
| --- | --- | --- |
### Phase 1–4 Summary (Implemented)

- **Phase 1 — Model, Policy & Per-Repo Isolation:** SQLite `v25.sql` (`studio_project_repos`), `StudioManifest.repositories` (with `issue_key_prefix`, `depends_on`, `verify_commands`), `StudioSessionPolicy.extra_roots` wired into `PolicyEngine`, per-repo `AGENTS.md` isolation, `GET/PUT/DELETE /repos`, Project Settings → Repositories, multi-root `Files` explorer, PM readiness check listing attached repos.
- **Phase 2 — Per-Repo Tickets, Git Changes, Checkpoints & Watcher:** `repoAlias` and `repoIssueNumbers` in `studio/plan.json`, independent per-repo issue key numbering (`API-1`, `WEB-1`), per-repo commit lookup scanning, `*_in_repo` Git Changes and Checkpoints methods, multi-root debounced watcher emitting `<alias>:<rel>` (keeping trust files, `plan.json`, `reviews.json`, and asset reindex primary-only), `?repo=<alias>` on `/changes*` and `/checkpoints*`, `studio_list_repos` tool, and Board/Changes repository filters & switchers.
- **Phase 3 — Per-Repo Execution, Worktrees, Commits & Rule Isolation:** Scoped per-repo `MAX_PARALLEL_CRS`, `owned_paths` conflict checks, and `In Review` queue serialization while keeping `unmet_cr_dependencies` global across repos; per-repo `cwd`, `worktree`, checkpoints, and single-repo commits (omitting primary `studio/plan.json` / `studio/reviews.json` from secondary repo commits); target-repo-only `AGENTS.md` injection (`resolve_*_role_prompt_for_repo`) and target-repo `verify_commands`.
- **Phase 4 — Cross-Repo Dependency Graph, Impact Warnings & Role `repo_scope`:** `GET /api/studio/projects/:id/repos/graph` returning repo nodes, ticket counts, repo edges, cross-repo ticket `depends_on` links, and active upstream contract-change impact warnings (surfaced in PM readiness context and Project Settings → Repositories); optional `repo_scope` on `StudioCustomRoleSpec` enforcing role-level repository access limits.

## 9. Recorded Decisions

| ID | Decision | Rationale |
| --- | --- | --- |
| **D1** | Per-repo tickets with unique `issue_key_prefix` per repo (`repo_alias`, default `"primary"`) and cross-repo `depends_on` links. | Keeps each repo independent while gating integration tickets until prerequisite tickets in other repos reach `applied`. |
| **D2** | Per-repo commits (one ticket commits in one target repository). | Eliminates partial cross-repo commit states and complex multi-repo rollback logic. |
| **D3** | Per-repo concurrency, worktree limits, and `In Review` queue serialization. | Prevents work or QA in one repository from stalling independent repositories. |
| **D4** | Primary `cwd` + explicit mount paths with strict per-repo rule/standards isolation (target repo `ReadWrite`, dependency repos `ReadOnly`, unrelated repos `None`). | Preserves each repository's own `AGENTS.md`, coding standards, linters, and `verify_commands` without rule bleed across repos. |
