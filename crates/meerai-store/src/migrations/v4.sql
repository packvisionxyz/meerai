ALTER TABLE sessions ADD COLUMN effort TEXT;
ALTER TABLE sessions ADD COLUMN temperature REAL;

ALTER TABLE hub_agents ADD COLUMN effort TEXT;
ALTER TABLE hub_agents ADD COLUMN temperature REAL;

CREATE TABLE hub_workspaces (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    root_dir TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'active',
    orchestrator_provider TEXT,
    orchestrator_model TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX hub_workspaces_by_state ON hub_workspaces(state);

CREATE TABLE hub_workspace_dirs (
    workspace_id TEXT NOT NULL REFERENCES hub_workspaces(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    can_read INTEGER NOT NULL DEFAULT 1,
    can_edit INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (workspace_id, path)
);
