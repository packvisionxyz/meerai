CREATE TABLE IF NOT EXISTS studio_cr_log_entries (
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
CREATE INDEX IF NOT EXISTS studio_cr_log_by_cr
    ON studio_cr_log_entries(project_id, cr_id, timestamp_ms, id);
CREATE INDEX IF NOT EXISTS studio_cr_log_by_level
    ON studio_cr_log_entries(project_id, level, timestamp_ms);

CREATE VIRTUAL TABLE IF NOT EXISTS studio_cr_log_fts USING fts5(
    message, source,
    content='studio_cr_log_entries', content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS studio_cr_log_fts_insert
AFTER INSERT ON studio_cr_log_entries BEGIN
    INSERT INTO studio_cr_log_fts(rowid, message, source)
    VALUES (new.id, new.message, new.source);
END;

CREATE TRIGGER IF NOT EXISTS studio_cr_log_fts_delete
AFTER DELETE ON studio_cr_log_entries BEGIN
    INSERT INTO studio_cr_log_fts(studio_cr_log_fts, rowid, message, source)
    VALUES ('delete', old.id, old.message, old.source);
END;

CREATE TRIGGER IF NOT EXISTS studio_cr_log_fts_update
AFTER UPDATE ON studio_cr_log_entries BEGIN
    INSERT INTO studio_cr_log_fts(studio_cr_log_fts, rowid, message, source)
    VALUES ('delete', old.id, old.message, old.source);
    INSERT INTO studio_cr_log_fts(rowid, message, source)
    VALUES (new.id, new.message, new.source);
END;

CREATE TABLE IF NOT EXISTS studio_history_docs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    issue_key TEXT NOT NULL,
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    body TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    UNIQUE(project_id, issue_key)
);
CREATE INDEX IF NOT EXISTS studio_history_docs_by_project_status
    ON studio_history_docs(project_id, status, updated_at_ms DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS studio_history_docs_fts USING fts5(
    issue_key, title, body,
    content='studio_history_docs', content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS studio_history_docs_fts_insert
AFTER INSERT ON studio_history_docs BEGIN
    INSERT INTO studio_history_docs_fts(rowid, issue_key, title, body)
    VALUES (new.id, new.issue_key, new.title, new.body);
END;

CREATE TRIGGER IF NOT EXISTS studio_history_docs_fts_delete
AFTER DELETE ON studio_history_docs BEGIN
    INSERT INTO studio_history_docs_fts(studio_history_docs_fts, rowid, issue_key, title, body)
    VALUES ('delete', old.id, old.issue_key, old.title, old.body);
END;

CREATE TRIGGER IF NOT EXISTS studio_history_docs_fts_update
AFTER UPDATE ON studio_history_docs BEGIN
    INSERT INTO studio_history_docs_fts(studio_history_docs_fts, rowid, issue_key, title, body)
    VALUES ('delete', old.id, old.issue_key, old.title, old.body);
    INSERT INTO studio_history_docs_fts(rowid, issue_key, title, body)
    VALUES (new.id, new.issue_key, new.title, new.body);
END;

ALTER TABLE studio_generation_jobs ADD COLUMN cr_id TEXT;
CREATE INDEX IF NOT EXISTS studio_jobs_by_cr
    ON studio_generation_jobs(project_id, cr_id, created_at_ms);

ALTER TABLE studio_projects ADD COLUMN log_retention_days_info INTEGER;

UPDATE studio_generation_jobs
SET cr_id = json_extract(params_json, '$.changeRequestId')
WHERE json_valid(params_json)
  AND json_type(params_json, '$.changeRequestId') = 'text'
  AND TRIM(json_extract(params_json, '$.changeRequestId')) != '';

INSERT INTO studio_cr_log_entries (
    project_id, cr_id, timestamp_ms, level, source, message, job_id, subtask_id
)
SELECT
    j.project_id,
    j.cr_id,
    COALESCE(CAST(json_extract(e.value, '$.timestampMs') AS INTEGER), j.created_at_ms),
    COALESCE(NULLIF(TRIM(CAST(json_extract(e.value, '$.level') AS TEXT)), ''), 'info'),
    COALESCE(NULLIF(TRIM(CAST(json_extract(e.value, '$.source') AS TEXT)), ''), j.worker_role),
    COALESCE(CAST(json_extract(e.value, '$.message') AS TEXT), ''),
    COALESCE(NULLIF(CAST(json_extract(e.value, '$.jobId') AS TEXT), ''), MIN(j.id)),
    COALESCE(
        NULLIF(CAST(json_extract(e.value, '$.subtaskId') AS TEXT), ''),
        NULLIF(CAST(json_extract(j.params_json, '$.subtaskId') AS TEXT), '')
    )
FROM studio_generation_jobs j, json_each(j.params_json, '$.logs') e
WHERE j.cr_id IS NOT NULL
  AND json_valid(j.params_json)
  AND json_type(j.params_json, '$.logs') = 'array'
  AND json_type(e.value) = 'object'
GROUP BY
    j.project_id,
    j.cr_id,
    COALESCE(CAST(json_extract(e.value, '$.timestampMs') AS INTEGER), j.created_at_ms),
    COALESCE(NULLIF(TRIM(CAST(json_extract(e.value, '$.level') AS TEXT)), ''), 'info'),
    COALESCE(NULLIF(TRIM(CAST(json_extract(e.value, '$.source') AS TEXT)), ''), j.worker_role),
    COALESCE(CAST(json_extract(e.value, '$.message') AS TEXT), '');
