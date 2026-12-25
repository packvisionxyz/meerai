CREATE TABLE hub_agents (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    workspace TEXT NOT NULL,
    agent_definition TEXT,
    instructions TEXT,
    provider TEXT,
    model TEXT,
    approval_mode TEXT NOT NULL,
    tool_profile TEXT NOT NULL DEFAULT 'full',
    allowed_tools_json TEXT,
    permissions_yaml TEXT,
    workspace_isolation TEXT NOT NULL DEFAULT 'shared_lock',
    run_deadline_secs INTEGER NOT NULL,
    max_cost_usd REAL,
    max_concurrency INTEGER,
    role TEXT NOT NULL,
    managed_by TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    notify_manager TEXT NOT NULL DEFAULT 'always',
    state TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE UNIQUE INDEX hub_agents_one_active_orchestrator_per_workspace
    ON hub_agents(workspace) WHERE role = 'orchestrator' AND state = 'active';
CREATE INDEX hub_agents_by_workspace ON hub_agents(workspace, role, state);

CREATE TABLE hub_triggers (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    spec TEXT NOT NULL,
    auth_mode TEXT NOT NULL DEFAULT 'bearer',
    prompt TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    next_fire_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX hub_triggers_due ON hub_triggers(enabled, next_fire_ms);

CREATE TABLE hub_tasks (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    orchestrator_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    status TEXT NOT NULL,
    assigned_agent_id TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    active_run_id TEXT REFERENCES hub_runs(id) ON DELETE SET NULL,
    summary TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE INDEX hub_tasks_by_workspace ON hub_tasks(workspace, status, updated_at_ms DESC);

CREATE TABLE hub_runs (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    trigger_id TEXT REFERENCES hub_triggers(id) ON DELETE SET NULL,
    task_id TEXT REFERENCES hub_tasks(id) ON DELETE SET NULL,
    parent_run_id TEXT REFERENCES hub_runs(id) ON DELETE SET NULL,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    prompt TEXT NOT NULL,
    origin TEXT NOT NULL,
    state TEXT NOT NULL,
    parked_reason TEXT,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER,
    last_event_at_ms INTEGER,
    est_cost_usd REAL,
    error TEXT
);

CREATE INDEX hub_runs_by_agent ON hub_runs(agent_id, started_at_ms DESC);
CREATE INDEX hub_runs_by_state ON hub_runs(state);

ALTER TABLE sessions ADD COLUMN agent_id TEXT REFERENCES hub_agents(id) ON DELETE SET NULL;
ALTER TABLE sessions ADD COLUMN external_thread_key TEXT;
CREATE INDEX IF NOT EXISTS sessions_by_agent ON sessions(agent_id, updated_at_ms DESC);
CREATE UNIQUE INDEX IF NOT EXISTS sessions_by_agent_thread_key
    ON sessions(agent_id, external_thread_key) WHERE external_thread_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS usage_ledger_by_agent_time ON usage_ledger(agent_id, ts_ms);

CREATE TABLE hub_workspace_links (
    from_workspace TEXT NOT NULL,
    to_workspace TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (from_workspace, to_workspace),
    CHECK (from_workspace <> to_workspace)
);
