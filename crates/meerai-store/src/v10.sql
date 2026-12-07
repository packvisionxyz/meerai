CREATE TABLE hub_env_entries (
    workspace TEXT NOT NULL,
    key TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_secret INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace, key)
);
CREATE INDEX hub_env_entries_by_ws ON hub_env_entries(workspace, key);

CREATE TABLE hub_env_requests (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    worker_id TEXT NOT NULL,
    worker_name TEXT NOT NULL,
    session_id TEXT,
    key TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_secret INTEGER NOT NULL DEFAULT 1,
    kind TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL,
    target_agent_id TEXT,
    decision_note TEXT,
    decided_by TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX hub_env_requests_by_ws_status ON hub_env_requests(workspace, status, created_at_ms DESC);
