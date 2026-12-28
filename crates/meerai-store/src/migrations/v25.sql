CREATE TABLE IF NOT EXISTS studio_project_repos (
    project_id TEXT NOT NULL REFERENCES studio_projects(id) ON DELETE CASCADE,
    alias TEXT NOT NULL,
    root_path TEXT NOT NULL,
    access_mode TEXT NOT NULL DEFAULT 'read_only',
    is_git_repo INTEGER NOT NULL DEFAULT 0,
    default_branch TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (project_id, alias)
);
CREATE INDEX IF NOT EXISTS idx_studio_project_repos_project
    ON studio_project_repos(project_id);
