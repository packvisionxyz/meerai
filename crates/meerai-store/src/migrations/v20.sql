UPDATE hub_agents
SET terminated_at_ms = updated_at_ms
WHERE state = 'terminated' AND terminated_at_ms IS NULL;

CREATE INDEX IF NOT EXISTS hub_triggers_by_agent ON hub_triggers(agent_id);
CREATE INDEX IF NOT EXISTS hub_runs_by_session ON hub_runs(session_id, started_at_ms DESC);
CREATE INDEX IF NOT EXISTS hub_runs_by_trigger ON hub_runs(trigger_id);
CREATE INDEX IF NOT EXISTS hub_tasks_by_active_run ON hub_tasks(active_run_id);
CREATE INDEX IF NOT EXISTS hub_connector_items_by_session ON hub_connector_items(session_id);
CREATE INDEX IF NOT EXISTS hub_connector_items_by_kind_req_status
    ON hub_connector_items(kind, request_id, status);
