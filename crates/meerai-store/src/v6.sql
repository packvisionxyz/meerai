ALTER TABLE hub_agents ADD COLUMN capabilities_json TEXT;

CREATE TABLE hub_permission_requests (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    worker_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    worker_name TEXT NOT NULL,
    session_id TEXT,
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    requested_level TEXT NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL,
    decision_note TEXT,
    decided_by TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX hub_permission_requests_by_workspace
    ON hub_permission_requests(workspace, status, created_at_ms DESC);
CREATE INDEX hub_permission_requests_by_worker
    ON hub_permission_requests(worker_id, status, created_at_ms DESC);
