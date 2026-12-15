CREATE TABLE hub_signals (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    agent_id TEXT,
    run_id TEXT,
    kind TEXT NOT NULL,
    payload TEXT NOT NULL,
    chain_depth INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    delivered_at_ms INTEGER
);
CREATE INDEX hub_signals_pending ON hub_signals(workspace, delivered_at_ms, created_at_ms);

ALTER TABLE hub_workspaces ADD COLUMN dispatch_held INTEGER NOT NULL DEFAULT 0;

DROP TABLE IF EXISTS hub_webhook_dedup;
