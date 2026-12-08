CREATE TABLE IF NOT EXISTS hub_audit (
    id TEXT PRIMARY KEY NOT NULL,
    at_ms INTEGER NOT NULL,
    workspace TEXT,
    actor_kind TEXT NOT NULL,
    actor_id TEXT,
    action TEXT NOT NULL,
    target_kind TEXT,
    target_id TEXT,
    outcome TEXT NOT NULL,
    detail TEXT,
    source_ip TEXT
);
CREATE INDEX IF NOT EXISTS hub_audit_by_time ON hub_audit(at_ms DESC);
CREATE INDEX IF NOT EXISTS hub_audit_by_workspace ON hub_audit(workspace, at_ms DESC);
CREATE INDEX IF NOT EXISTS hub_audit_by_action ON hub_audit(action, at_ms DESC);
