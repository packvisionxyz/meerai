CREATE TABLE IF NOT EXISTS studio_projects (
    id TEXT PRIMARY KEY NOT NULL,
    root_path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    studio_kind TEXT NOT NULL,
    modules_json TEXT NOT NULL DEFAULT '[]',
    target_runtime TEXT,
    manifest_sha256 TEXT,
    last_indexed_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS studio_project_links (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    linked_project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    allowed_roots_json TEXT NOT NULL DEFAULT '[]',
    pinned_sha256 TEXT,
    read_only INTEGER NOT NULL DEFAULT 1,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, alias)
);

CREATE TABLE IF NOT EXISTS studio_worker_configs (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    role_id TEXT NOT NULL,
    provider TEXT,
    model TEXT,
    effort TEXT,
    mcp_servers_json TEXT NOT NULL DEFAULT '[]',
    tool_profile TEXT NOT NULL,
    approval_mode TEXT NOT NULL,
    max_cost_usd REAL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, role_id)
);

CREATE TABLE IF NOT EXISTS studio_assets (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    kind TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    metadata_json TEXT NOT NULL,
    diagnostics_json TEXT NOT NULL DEFAULT '[]',
    thumbnail_rel_path TEXT,
    parse_state TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    UNIQUE(project_id, rel_path)
);
CREATE INDEX IF NOT EXISTS studio_assets_by_project_kind ON studio_assets(project_id, kind);
CREATE INDEX IF NOT EXISTS studio_assets_by_project_state ON studio_assets(project_id, parse_state);

CREATE TABLE IF NOT EXISTS studio_generation_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    job_kind TEXT NOT NULL DEFAULT 'generate',
    worker_role TEXT NOT NULL,
    mcp_server TEXT,
    mcp_tool TEXT,
    status TEXT NOT NULL,
    prompt_text TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    seed TEXT,
    source_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    output_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    cost_usd REAL,
    error_message TEXT,
    created_at_ms INTEGER NOT NULL,
    completed_at_ms INTEGER
);
CREATE INDEX IF NOT EXISTS studio_jobs_by_project_status ON studio_generation_jobs(project_id, status, created_at_ms DESC);
CREATE INDEX IF NOT EXISTS studio_jobs_by_output_asset ON studio_generation_jobs(output_asset_id);

CREATE TABLE IF NOT EXISTS studio_asset_edges (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    from_asset_id TEXT NOT NULL REFERENCES studio_assets(id) ON DELETE CASCADE,
    to_rel_path TEXT NOT NULL,
    to_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    relation TEXT NOT NULL,
    PRIMARY KEY (from_asset_id, to_rel_path, relation)
);
CREATE INDEX IF NOT EXISTS studio_asset_edges_by_target ON studio_asset_edges(project_id, to_rel_path);

CREATE TABLE IF NOT EXISTS studio_eval_runs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    suite_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    git_ref TEXT,
    models_json TEXT NOT NULL DEFAULT '[]',
    status TEXT NOT NULL,
    summary_json TEXT NOT NULL DEFAULT '{}',
    total_cost_usd REAL,
    started_at_ms INTEGER NOT NULL,
    completed_at_ms INTEGER
);
CREATE INDEX IF NOT EXISTS studio_eval_runs_by_project ON studio_eval_runs(project_id, started_at_ms DESC);

CREATE TABLE IF NOT EXISTS studio_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    source_kind TEXT NOT NULL,
    source_ref TEXT,
    image_rel_path TEXT NOT NULL,
    width_px INTEGER NOT NULL,
    height_px INTEGER NOT NULL,
    camera_json TEXT,
    anim_state_json TEXT,
    content_sha256 TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS studio_snapshots_by_asset ON studio_snapshots(project_id, asset_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS studio_reviews (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    asset_id TEXT NOT NULL REFERENCES studio_assets(id) ON DELETE CASCADE,
    snapshot_id TEXT REFERENCES studio_snapshots(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    severity TEXT NOT NULL,
    anchor_kind TEXT NOT NULL,
    anchor_json TEXT NOT NULL,
    session_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS studio_reviews_by_project_status ON studio_reviews(project_id, status);
CREATE INDEX IF NOT EXISTS studio_reviews_by_asset ON studio_reviews(asset_id, status);

CREATE TABLE IF NOT EXISTS studio_review_comments (
    id TEXT PRIMARY KEY NOT NULL,
    review_id TEXT NOT NULL REFERENCES studio_reviews(id) ON DELETE CASCADE,
    author_kind TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS studio_playtest_runs (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    command_display TEXT NOT NULL,
    state TEXT NOT NULL,
    exit_code INTEGER,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER
);
CREATE INDEX IF NOT EXISTS studio_playtest_runs_by_project ON studio_playtest_runs(project_id, started_at_ms DESC);
