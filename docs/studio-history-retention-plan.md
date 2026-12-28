# Studio Worker History: Durable Logs, Ticket Summaries, and Retention

Plan to make Studio worker activity logs durable and searchable, to record a short per-ticket summary in Git, and to bound the growth of raw logs.

| | |
| --- | --- |
| **Status** | Implemented (Phases 1–4 consolidated on SQLite schema `v26`; verified on 2026-12-28). |
| **Audience** | Contributors, Studio operators, reviewers |
| **Scope** | `meerai-store` (schema `v26`), `meerai-studio-core` (`STUDIO_HISTORY_DIR`), `meerai-studio` (`history.rs`, `engine.rs`, `workers.rs`, `change_requests.rs`, `commit.rs`, `completion.rs`, `indexer.rs`, `watcher.rs`, `toolset.rs`), `meerai-engine` (`studio.rs`), `meerai-daemon` (`server/studio.rs`), `meerai-protocol` (`studio.rs`), `meerai-desktop` (Studio Change Request detail, History Search, Project Settings) |
| **Related** | [studio.md](studio.md) · [studio-workers.md](studio-workers.md) · [sqlite-vault-control-plane-plan.md](sqlite-vault-control-plane-plan.md) · [threat-model.md](threat-model.md) · [AGENTS.md](../AGENTS.md) |

## 1. Overview

Studio workers write activity entries while they run a Change Request (CR, also called a ticket). The Change Request detail dialog shows them as "Activity & Logs". Operators do not delete tickets. They keep tickets as a searchable record of past work. The current log storage does not support that purpose: old logs drop out of the dialog, live logs vanish on restart, and nothing is searchable.

This plan has four goals:

1. Store every log entry durably and read it by ticket, with no hidden window.
2. Write one short summary file per finished ticket (`applied` or `cancelled`) into the Git-tracked working tree. The files are kept forever, so the history is shared and searchable with `git grep`.
3. Bound the growth of raw logs with an operator-owned, opt-in retention rule that never touches decisions, errors, or summaries.
4. Make history searchable and retrievable only on demand (lazy), for operators and for workers. History is not indexed as an asset and is not put into prompts.

Raw logs stay machine-local. They are large, noisy, and may hold local paths. Only the generated summary goes into Git.

## 2. Implemented

Worker logs exist today in three places. None of them has a retention rule.

### 2.1 Log storage today

| Store | Holds | Limit | Removed when |
| --- | --- | --- | --- |
| SQLite `studio_generation_jobs.params_json` key `logs` (`meerai-store/src/migrations/v21.sql`) | Log entries of one worker job | Last 200 entries per job (`workers.rs`, `push_log`) | The project is deleted (`ON DELETE CASCADE` on `project_id`) |
| In-memory `StudioEngineInner.cr_logs` (`meerai-studio/src/engine.rs`) | Live log entries per ticket | Last 400 entries per ticket | The daemon restarts. `delete_change_request` does not clear it. |
| `studio/plan.json` (`meerai-studio/src/board_store.rs`) | Ticket `history`, subtask `handoffNote`, `lastReviewSummary`, `reviewOutcome`, `costUsd`, `outputPaths` | Last 100 `history` entries per ticket (`MAX_TICKET_HISTORY_ENTRIES`) | The ticket is deleted |

`StudioEngine::list_cr_logs` builds the dialog view. It reads the logs from the ticket's job rows, adds the in-memory entries, sorts them, removes duplicates, and keeps the last 400 entries.

### 2.2 Gaps

1. **Hidden window.** `list_cr_jobs` calls `list_jobs(project_id, 200)`. That query returns the newest 200 jobs of the whole project. The logs of an older ticket disappear from the dialog when 200 newer jobs exist, although the rows still exist.
2. **Lost live entries.** Entries held only in `cr_logs` (for example `decision` entries written by the scheduler or reviewer with `append_cr_log`) are lost on restart. Only entries that were also written to a job survive.
3. **No search.** Nothing indexes log text.
4. **Unbounded growth.** Nothing removes job rows or their logs, except project deletion.
5. **Unshared history.** The useful narrative (handoff notes, review rounds, decisions, cost) lives only in `plan.json` fields that are capped or overwritten, and in local SQLite that teammates never see.

### 2.3 Git-tracked board state (unchanged by this plan)

`studio/plan.json` and `studio/reviews.json` are tracked in Git. `.meerai/board-runtime.json` is gitignored and holds machine-local pointers. Commit hashes are not stored in `plan.json`, so a commit never dirties it. See [studio.md](studio.md) §2.3.

When a ticket reaches status `applied`, `apply_change_request_with_options` writes the board files into the ticket commit if `auto_commit` is on. The commit subject carries the issue key (`crate::commit::format_ticket_commit`). The summary file in this plan reuses that path.

## 3. Implementation Summary

All four phases are implemented and consolidated into SQLite schema `v26` (`crates/meerai-store/src/migrations/v26.sql`). Key implementation refinements:

- **Single `v26` migration:** Combines `studio_cr_log_entries` + `studio_cr_log_fts`, `studio_generation_jobs.cr_id`, `studio_projects.log_retention_days_info`, and `studio_history_docs` + `studio_history_docs_fts` with guarded JSON1 backfill (`json_valid` / `json_type`).
- **Typed log levels & retention scope:** `StudioCrLogLevel` covers `info`, `tool`, `output`, `warning`, `decision`, and `error`. Retention prunes only routine entries (`info`, `tool`, `output`) of finished tickets (`applied` with summary file present, or `cancelled`). `decision`, `error`, and `warning` entries are never pruned.
- **Exact cursor pagination:** `StudioCrLogEntryDto` includes `id`, and `StudioChangeRequestDetailResponse` includes `hasMoreLogs` and `totalLogCount`. `logBefore=<timestamp_ms>:<id>` paginates exactly with no duplicate merges from `params_json.logs`.
- **Commit scope & model metadata:** `commit.rs` ignores `studio/history/` during scope inference. `workers.rs` persists resolved `provider`, `model`, and `acpPreset` into job `params_json` so summary front matter lists models alongside roles.
- **Lazy worker & operator search:** `studio_search_history` and `studio_get_history` are available in all profiles including `readonly`, restrict worker log hits to `decision`/`error`, and wrap results in `<dataSource:ticket-history>` tags labeled as historical data, not instructions.

| Phase | Item | Gate |
| --- | --- | --- |
| 1 | Durable log table and ticket-indexed job lookup (schema `v26`) | Implemented |
| 2 | Per-ticket summary file `studio/history/<ISSUE_KEY>.md` for `applied` and `cancelled` tickets, kept forever | Implemented |
| 3 | Opt-in retention for routine (`info`, `tool`, `output`) log entries of finished tickets | Implemented |
| 4 | Lazy history search and retrieval: daemon endpoints, desktop search, and read-only worker tools | Implemented |

### 3.0 Recorded decisions

The operator made these decisions on the first review of this plan.

| # | Decision | Effect on the plan |
| --- | --- | --- |
| D1 | Cancelled tickets also keep history. | Phase 2 writes a summary for `cancelled` as well as `applied`. |
| D2 | Workers may search history. | Phase 4 adds read-only worker tools, with the limits in §3.4. |
| D3 | Summary files are kept forever, one file per ticket. Retention never deletes them. | Phase 3 touches only raw `info` log rows. §5 records the invariant. |
| D4 | History is not indexed by the Studio indexer. It is searched and retrieved only when needed (lazy). | `reindex_project` skips `studio/history/`. Phase 4 owns search. No history text enters a prompt or the asset index unless a tool call asks for it. |

### 3.1 Phase 1: Durable log table

**Description.** One table holds every ticket log entry. Writers insert rows directly. The dialog reads rows by ticket. This removes the hidden window and the loss on restart.

**Schema (`v26`, `crates/meerai-store/src/migrations/v26.sql`):**

```sql
CREATE TABLE studio_cr_log_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    cr_id TEXT NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    level TEXT NOT NULL,
    source TEXT NOT NULL,
    message TEXT NOT NULL,
    job_id TEXT,
    subtask_id TEXT
);
CREATE INDEX studio_cr_log_by_cr ON studio_cr_log_entries(project_id, cr_id, timestamp_ms, id);
CREATE INDEX studio_cr_log_by_level ON studio_cr_log_entries(project_id, level, timestamp_ms);

CREATE VIRTUAL TABLE studio_cr_log_fts USING fts5(
    message, source,
    content='studio_cr_log_entries', content_rowid='id'
);
-- insert, delete, and update triggers keep studio_cr_log_fts in sync

ALTER TABLE studio_generation_jobs ADD COLUMN cr_id TEXT;
CREATE INDEX studio_jobs_by_cr ON studio_generation_jobs(project_id, cr_id, created_at_ms);
```

`job_id` has no foreign key. A later job prune must not remove log rows.

**Write path.**

- `StudioEngine::append_cr_log_for_task` inserts a row instead of pushing to `cr_logs`. The `cr_logs` map and its 400-entry cap are removed.
- Job-level `push_log` closures in `workers.rs` keep writing `params_json.logs` (last 200 per job). The desktop "Worker Runs" view reads that key (`studio_api_client.dart`, `StudioJobInfo`), so it stays unchanged. The table is the source of truth for the ticket view.
- Job creation and update set `studio_generation_jobs.cr_id` from `params.changeRequestId`.

**Read path.**

- `list_cr_jobs` queries `WHERE project_id = ? AND cr_id = ?` plus the job ids linked from subtasks. It no longer scans the newest 200 jobs of the project.
- `list_cr_logs` reads rows by ticket. The duplicate-removal and merge code is removed.
- The detail endpoint returns the last 400 entries by default. Add optional query parameters `logLimit` and `logBefore` (timestamp and id cursor). The dialog gets a "Load older" action. `StudioCrLogEntryDto` keeps its serialized names. The new parameters are additive.

**Backfill.** The `v26` migration copies existing job logs with SQLite JSON1:

```sql
INSERT INTO studio_cr_log_entries (...)
SELECT ... FROM studio_generation_jobs j, json_each(j.params_json, '$.logs') e
WHERE json_extract(j.params_json, '$.changeRequestId') IS NOT NULL;
UPDATE studio_generation_jobs SET cr_id = json_extract(params_json, '$.changeRequestId');
```

The backfill removes exact duplicates on `(cr_id, timestamp_ms, level, source, message)`. In-memory entries from before the upgrade are not recoverable.

**Ticket deletion.** `delete_change_request` also deletes that ticket's log rows. Operators do not delete tickets in normal use, but the API exists.

**Tests.** One store test: insert entries for a ticket, insert more than 200 newer jobs for other tickets, reopen the store, and assert that all entries of the first ticket are still returned. This covers the hidden-window regression.

### 3.2 Phase 2: Per-ticket summary file

**Description.** When a ticket reaches `applied` or `cancelled`, Studio writes `studio/history/<ISSUE_KEY>.md` into the primary repository workspace, next to `studio/plan.json`. The file records what was done and why, in a form that people and `git grep` can read. One file per ticket avoids merge conflicts, which a single shared history file would cause.

**Trigger.**

- `applied`: in `apply_change_request_with_options`, after the status becomes `applied` and before the list of paths for the auto-commit is built. The path is added to `touched_paths` for primary-repo tickets, in the same place as `studio/plan.json` and `studio/reviews.json`. With `auto_commit` off, the file stays a workspace change and shows in the normal changes panel.
- `cancelled` (D1): at the point where a ticket moves to `cancelled`. The cancel path has no auto-commit today, so the file stays a workspace change and the operator commits it with the board files. During Phase 2, find the single status-transition point so that every route to `cancelled` writes the file. The front matter uses `status: cancelled` and records the last attention reason and the last history entry as the reason.

Tickets of a secondary repository write the file into the primary workspace, next to `studio/plan.json`, because the board lives there.

**Content.** The file has a YAML front matter block and fixed sections. The renderer is a pure function of the ticket state and the table, so a re-apply produces the same file.

```markdown
---
key: PRO-12
title: <title>
status: applied            # or cancelled
milestone: <milestone title or none>
repo: <alias or primary>
executionMode: git_worktree
reviewRounds: 2
lastReviewVerdict: approved
totalCostUsd: 1.84
createdAt: 2026-12-28T10:00:00Z
appliedAt: 2026-12-28T12:30:00Z
roles: [artist-3d, critic-qa]
---

# PRO-12: <title>

## Brief
## Acceptance criteria        (each criterion with its result)
## Subtasks                   (title, kind, role, status, cost, review outcome)
## Handoff notes              (per subtask, capped)
## Review summary             (last review summary and round count)
## Outputs                    (output paths)
## Decisions and errors       (level decision or error from the log table, capped)
## Ticket history             (from plan.json history)
```

**Rules.**

- Header comment: "Generated by Studio. Edits are overwritten when the ticket is applied or cancelled again."
- Files are kept forever and are never pruned (D3). There is one file per ticket. A total size cap of 64 KB per file, with a visible truncation marker, bounds the repository growth.
- No commit hash in the file. The file is part of the ticket commit and cannot contain its own hash. The commit subject carries the issue key, so `git log --grep PRO-12` finds the commit. This matches the rule that Git hashes stay out of tracked board files.
- Size caps: each handoff note uses `extract_handoff_summary` with a fixed character limit. The "Decisions and errors" section keeps at most 50 entries, each cut to 500 characters.
- Redaction: pass all free text through `meerai_agents::redact_text` before writing. Include only `decision` entries, `error` entries, notes, and summaries. Do not include raw tool output, prompts, or `info` entries.
- Treat `studio/history/` like board metadata in `is_studio_board_metadata_path`, so workers do not list it as their own output and cannot forge history through normal output tracking. The engine, not a worker, writes the file.
- Skip `studio/history/` in `reindex_project` (`meerai-studio/src/indexer.rs`), next to the existing `.git/` and sensitive-path checks. The indexer otherwise walks every non-ignored file, so it would index the summaries as assets (D4). Search for history is Phase 4.

**Tests.** One render test for a ticket with long notes and many decisions. It asserts the caps, the redaction, and that rendering twice gives identical bytes.

### 3.3 Phase 3: Opt-in retention of raw `info` entries

**Description.** Raw logs of finished tickets keep growing. This phase removes only low-value entries, and only when the operator asks for it.

**Rule.** A prune pass deletes rows where all of these are true:

- `level = 'info'`.
- `timestamp_ms` is older than the operator's cutoff (`retentionDaysInfo`).
- The ticket status is `applied` or `cancelled`.
- For `applied` tickets, `studio/history/<KEY>.md` exists in the workspace. If the file is missing, skip the ticket.

`error` and `decision` rows are never pruned. Summary files and `plan.json` are never touched. Job rows are not pruned.

**Configuration.** The setting is operator-owned and lives in SQLite, next to `automation_policy_json` on `studio_projects`. It is not read from `studio.jsonc`, because project files must not decide what local data is deleted. Default is off (keep everything). The operator sets `retentionDaysInfo` per project in Project Settings.

**Schedule.** One pass at daemon start and then once a day. Each pass deletes in batches of 1,000 rows so it never holds the database lock for long. The pass logs how many rows it removed. It does not run `VACUUM`.

**Tests.** One test: with retention on, an old `info` row of an applied ticket with a summary file is removed, and an old `error` row, an old `info` row of an in-progress ticket, and an old `info` row of an applied ticket without a summary file are kept.

### 3.4 Phase 4: Search

**Description.** Make the history findable and retrievable on demand, from the product and from workers, without indexing it or loading it into prompts. A search returns short snippets. A second call retrieves one ticket's full summary.

**Two sources, one search.**

- Log rows: FTS5 over `studio_cr_log_fts` (Phase 1). These exist only on the machine that ran the work.
- Summary files: a derived index table, `studio_history_docs(project_id, issue_key, title, status, body)` with its own FTS5 table, added in schema `v27`. Summaries pulled from teammates through Git have no local log rows, so search must cover the files. The table is a rebuildable cache of the files. It is filled by scanning `studio/history/*.md` when the project opens and when the workspace watcher reports a change under that directory. Dropping it loses nothing.

Use the `fts_match_query` approach in `meerai-store/src/memory.rs` to sanitize every query.

**Daemon API (additive).**

- `GET /api/studio/projects/{id}/history/search?q=&status=&limit=` returns up to `limit` hits (default 20, maximum 50). Each hit has issue key, title, source (`summary` or `log`), timestamp, level for log hits, and a snippet of at most 240 characters.
- `GET /api/studio/projects/{id}/history/{issueKey}` returns the summary file content, capped. It returns 404 if the file does not exist.

**Desktop.** A search field in the Activity & Logs dialog (within one ticket), and a history search entry in the Studio search dialog (whole project). The asset search (`Cmd+Option+F`) does not include history, because the indexer skips it (D4).

**Worker tools (read-only, D2).**

- `studio_search_history` takes `query`, optional `status`, and `limit`. It returns the same hit shape as the endpoint.
- `studio_get_history` takes `issue_key` and returns the capped summary text.
- Both tools are allowed in every tool profile, including `readonly`, because they cannot change anything. Add them to the tool list in `meerai-studio/src/toolset.rs` and to the readonly allowlist.
- Limits that apply to workers: log hits are restricted to `decision` and `error` rows. Output is capped per call. The tool result is labeled as historical data from earlier tickets, not as instructions. The tool descriptions tell the worker to call them when earlier decisions may matter. Nothing is searched or inserted into a prompt automatically.

**Tests.** One test: after a summary file and a log row exist for different tickets, a search finds both. The worker tool never returns an `info` row.

## 4. Reference

### 4.1 Compatibility and parity

- `StudioCrLogEntryDto` and the detail response keep their serialized names. `logLimit` and `logBefore` are optional additions. Old clients still receive the last 400 entries.
- Studio runs in the desktop app, the daemon, and the headless CLI. It is not in `meerai-tui` (decision D3 in [studio.md](studio.md)), so no TUI change is needed.
- All new code stays in `meerai-store`, `meerai-studio`, `meerai-daemon`, and `meerai-protocol`. It does not import `meerai-hub`.
- Schema `v26` (Phase 1) and `v27` (Phase 4) follow `v25`. Both migrations are additive.
- The worker tools and endpoints in Phase 4 are additive. Existing roles, profiles, and DTOs are unchanged.

### 4.2 Data kept by each store after this plan

| Data | Where | Shared in Git | Bounded by |
| --- | --- | --- | --- |
| All log entries | `studio_cr_log_entries` | No | Phase 3 for `info` entries, if enabled |
| Summary search cache | `studio_history_docs` | No | Rebuilt from `studio/history/` |
| Per-job logs | `studio_generation_jobs.params_json.logs` | No | 200 entries per job (unchanged) |
| Ticket narrative | `studio/history/<KEY>.md` | Yes | Section caps and a 64 KB file cap (§3.2). Kept forever. |
| Board state | `studio/plan.json` | Yes | 100 history entries per ticket (unchanged) |

## 5. Invariants

- The log table is the source of truth for the ticket view. Readers never merge it with another source.
- History is retrieved lazily. It is never indexed as an asset, never injected into a prompt, and never loaded without a tool call or an operator action.
- History text returned to a worker is data from earlier tickets. It is labeled as such and is never an instruction.
- Summary files are kept forever, one per ticket. No prune pass, retention rule, or cleanup removes them.
- `studio_history_docs` is a cache. It can be dropped and rebuilt from `studio/history/` at any time.
- Raw logs never go into Git. Only the redacted, capped summary does.
- Retention never deletes `error` or `decision` entries, summary files, or board files.
- Retention policy is operator-owned and is never read from a project file.
- The summary renderer is deterministic, so a re-apply does not create a spurious diff.
- Log writes must not fail a worker job. A failed insert is logged and dropped, like the current in-memory append.

## 6. Settled open questions

| # | Question | Resolution |
| --- | --- | --- |
| 1 | Is one SQLite insert per log entry fast enough during busy worker runs? | Direct SQLite inserts are used first; failed inserts are dropped so worker jobs never fail. Batch on a channel only if profiling shows contention. |
| 2 | Are job models recorded in job params? | Resolved: `run_job_background` now persists resolved `provider`, `model`, and `acpPreset` into `params_json`, and the summary front matter lists `models`. |
| 3 | Recommended `retentionDaysInfo` value. | Defaults to off (`NULL`, keep all). Operators can configure 1–3650 days per project under Project Settings → Budgets & Modules → Log Retention. |
| 4 | Should `params_json.logs` stop being written once the desktop reads job logs from the table? | Deferred follow-up: `Worker Runs` (`studio_runs_tab.dart`) still reads `params_json.logs`. The ticket dialog reads solely from `studio_cr_log_entries`. |
| 5 | Does worker-searchable history need a per-role switch? | Not needed today; `studio_search_history` and `studio_get_history` are read-only, capped, and restrict log hits to `decision`/`error`. |
| 6 | Is 64 KB the right per-file cap for a summary? | Kept at 64 KB for summaries and API reads; worker tool reads cap at 16 KB. |

## 7. Documentation to update when built

- [studio.md](studio.md) §2.3: schema version, the new table, `studio/history/`, and the retention setting.
- [studio-workers.md](studio-workers.md): the history summary and the two history tools.
- The desktop `AGENTS.md` if the Activity & Logs dialog behavior changes.
