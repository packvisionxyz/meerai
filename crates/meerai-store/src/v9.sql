CREATE TABLE hub_runs_new (
    id TEXT PRIMARY KEY NOT NULL,
    agent_id TEXT NOT NULL REFERENCES hub_agents(id) ON DELETE CASCADE,
    trigger_id TEXT,
    task_id TEXT REFERENCES hub_tasks(id) ON DELETE SET NULL,
    parent_run_id TEXT REFERENCES hub_runs_new(id) ON DELETE SET NULL,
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

INSERT INTO hub_runs_new (
    id, agent_id, trigger_id, task_id, parent_run_id, session_id,
    prompt, origin, state, parked_reason, started_at_ms, ended_at_ms,
    last_event_at_ms, est_cost_usd, error
)
SELECT
    id, agent_id, trigger_id, task_id, parent_run_id, session_id,
    prompt, origin, state, parked_reason, started_at_ms, ended_at_ms,
    last_event_at_ms, est_cost_usd, error
FROM hub_runs;

DROP TABLE hub_runs;
ALTER TABLE hub_runs_new RENAME TO hub_runs;

CREATE INDEX hub_runs_by_agent ON hub_runs(agent_id, started_at_ms DESC);
CREATE INDEX hub_runs_by_state ON hub_runs(state);

DROP TABLE IF EXISTS hub_notifications;
DELETE FROM hub_triggers WHERE kind = 'schedule';
DROP INDEX IF EXISTS hub_triggers_due;
