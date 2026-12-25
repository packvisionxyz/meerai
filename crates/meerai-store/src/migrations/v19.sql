CREATE TABLE hub_agents_new (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    workspace TEXT NOT NULL,
    worker_type TEXT,
    lifecycle TEXT NOT NULL DEFAULT 'ephemeral',
    idle_ttl_secs INTEGER,
    terminated_at_ms INTEGER,
    agent_definition TEXT,
    instructions TEXT,
    provider TEXT,
    model TEXT,
    approval_mode TEXT NOT NULL,
    tool_profile TEXT NOT NULL DEFAULT 'full',
    allowed_tools_json TEXT,
    permissions_yaml TEXT,
    capabilities_json TEXT,
    workspace_isolation TEXT NOT NULL DEFAULT 'shared_lock',
    run_deadline_secs INTEGER NOT NULL,
    max_cost_usd REAL,
    cost_window TEXT NOT NULL DEFAULT 'lifetime',
    max_concurrency INTEGER,
    role TEXT NOT NULL,
    managed_by TEXT REFERENCES hub_agents_new(id) ON DELETE SET NULL,
    notify_manager TEXT NOT NULL DEFAULT 'always',
    state TEXT NOT NULL,
    effort TEXT,
    temperature REAL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

INSERT INTO hub_agents_new (
    id, name, workspace, worker_type, lifecycle, idle_ttl_secs, terminated_at_ms,
    agent_definition, instructions, provider, model, approval_mode, tool_profile,
    allowed_tools_json, permissions_yaml, capabilities_json, workspace_isolation,
    run_deadline_secs, max_cost_usd, cost_window, max_concurrency, role, managed_by,
    notify_manager, state, effort, temperature, created_at_ms, updated_at_ms
)
SELECT
    id, name, workspace,
    CASE WHEN role = 'orchestrator' THEN NULL ELSE COALESCE(agent_definition, 'custom') END,
    CASE WHEN role = 'orchestrator' THEN 'orchestrator' ELSE 'ephemeral' END,
    CASE WHEN role = 'orchestrator' THEN NULL ELSE 300 END,
    NULL,
    agent_definition, instructions, provider, model, approval_mode, tool_profile,
    allowed_tools_json, permissions_yaml, capabilities_json, workspace_isolation,
    run_deadline_secs, max_cost_usd, cost_window, max_concurrency, role, managed_by,
    notify_manager, state, effort, temperature, created_at_ms, updated_at_ms
FROM hub_agents;

DROP TABLE hub_agents;
ALTER TABLE hub_agents_new RENAME TO hub_agents;

CREATE UNIQUE INDEX hub_agents_one_active_orchestrator_per_workspace
    ON hub_agents(workspace) WHERE role = 'orchestrator' AND state = 'active';
CREATE UNIQUE INDEX hub_agents_active_name_per_workspace
    ON hub_agents(workspace, name) WHERE state != 'terminated';
CREATE INDEX hub_agents_by_workspace ON hub_agents(workspace, role, state);
CREATE INDEX hub_agents_by_worker_type ON hub_agents(workspace, worker_type, state);

CREATE TABLE hub_triggers_new (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT REFERENCES hub_agents(id) ON DELETE SET NULL,
    workspace TEXT,
    target_worker_type TEXT,
    kind TEXT NOT NULL,
    spec TEXT NOT NULL,
    auth_mode TEXT NOT NULL DEFAULT 'bearer',
    prompt TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    next_fire_ms INTEGER,
    timezone TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

INSERT INTO hub_triggers_new (
    id, agent_id, workspace, target_worker_type, kind, spec, auth_mode,
    prompt, enabled, next_fire_ms, timezone, created_at_ms, updated_at_ms
)
SELECT
    t.id, t.agent_id,
    (SELECT a.workspace FROM hub_agents a WHERE a.id = t.agent_id),
    NULL,
    t.kind, t.spec, t.auth_mode,
    t.prompt, t.enabled, t.next_fire_ms, t.timezone, t.created_at_ms, t.updated_at_ms
FROM hub_triggers t;

DROP TABLE hub_triggers;
ALTER TABLE hub_triggers_new RENAME TO hub_triggers;

CREATE INDEX hub_triggers_by_workspace ON hub_triggers(workspace);

ALTER TABLE project_memories ADD COLUMN scope TEXT NOT NULL DEFAULT 'workspace';
CREATE INDEX project_memories_by_scope
    ON project_memories(project_root, scope, pinned DESC, updated_at_ms DESC);
