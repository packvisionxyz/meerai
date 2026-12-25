CREATE TABLE IF NOT EXISTS mcp_tool_cache (
    workspace TEXT NOT NULL,
    server TEXT NOT NULL,
    tools_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (workspace, server)
);
