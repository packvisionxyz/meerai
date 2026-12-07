ALTER TABLE hub_runs ADD COLUMN chain_depth INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS hub_ingress (
    id TEXT PRIMARY KEY NOT NULL,
    kind TEXT NOT NULL,
    source_id TEXT NOT NULL,
    event_key TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    run_id TEXT,
    state TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS hub_ingress_by_event
    ON hub_ingress(kind, source_id, event_key);
CREATE INDEX IF NOT EXISTS hub_ingress_by_time ON hub_ingress(created_at_ms);
