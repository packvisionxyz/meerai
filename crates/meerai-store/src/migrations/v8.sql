ALTER TABLE hub_agents ADD COLUMN cost_window TEXT NOT NULL DEFAULT 'lifetime';
ALTER TABLE hub_workspaces ADD COLUMN max_cost_usd REAL;
ALTER TABLE hub_workspaces ADD COLUMN cost_window TEXT NOT NULL DEFAULT 'lifetime';
ALTER TABLE hub_triggers ADD COLUMN timezone TEXT;

CREATE TABLE hub_notifications (
    id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    agent_name TEXT NOT NULL,
    run_id TEXT NOT NULL,
    state TEXT NOT NULL,
    est_cost_usd REAL,
    summary TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    acknowledged INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX hub_notifications_by_time ON hub_notifications(created_at_ms DESC);

CREATE TABLE hub_escalated_questions (
    session_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    workspace TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (session_id, request_id)
);

CREATE TABLE hub_webhook_dedup (
    trigger_id TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    run_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (trigger_id, idempotency_key)
);
CREATE INDEX hub_webhook_dedup_by_time ON hub_webhook_dedup(created_at_ms);

CREATE TABLE hub_telegram_state (
    workspace TEXT PRIMARY KEY NOT NULL,
    last_update_id INTEGER NOT NULL DEFAULT 0,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE hub_telegram_items (
    short_id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    kind TEXT NOT NULL,
    session_id TEXT,
    request_id TEXT,
    permission_request_id TEXT,
    chat_id INTEGER NOT NULL,
    message_id INTEGER,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX hub_telegram_items_by_message ON hub_telegram_items(workspace, chat_id, message_id);
CREATE INDEX hub_telegram_items_by_request ON hub_telegram_items(workspace, kind, session_id, request_id);
CREATE INDEX hub_telegram_items_by_perm ON hub_telegram_items(permission_request_id);
CREATE INDEX hub_telegram_items_by_run ON hub_telegram_items(kind, request_id, status);
CREATE INDEX hub_telegram_items_by_session ON hub_telegram_items(session_id);
