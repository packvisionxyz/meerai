CREATE TABLE hub_connector_state (
    workspace TEXT NOT NULL,
    connector_id TEXT NOT NULL,
    cursor TEXT NOT NULL DEFAULT '',
    config_json TEXT NOT NULL DEFAULT '{}',
    connected INTEGER NOT NULL DEFAULT 0,
    last_error TEXT,
    last_poll_at_ms INTEGER,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace, connector_id)
);

CREATE TABLE hub_connector_items (
    short_id TEXT PRIMARY KEY NOT NULL,
    workspace TEXT NOT NULL,
    connector_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    session_id TEXT,
    request_id TEXT,
    permission_request_id TEXT,
    external_chat TEXT NOT NULL DEFAULT '',
    external_message_id TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX hub_connector_items_by_message
    ON hub_connector_items(workspace, connector_id, external_chat, external_message_id);
CREATE INDEX hub_connector_items_by_request
    ON hub_connector_items(workspace, connector_id, kind, session_id, request_id);
CREATE INDEX hub_connector_items_by_perm
    ON hub_connector_items(connector_id, permission_request_id);
CREATE INDEX hub_connector_items_by_run
    ON hub_connector_items(connector_id, kind, request_id, status);
