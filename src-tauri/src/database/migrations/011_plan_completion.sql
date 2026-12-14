-- App-wide settings, one JSON row.
CREATE TABLE app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL
);

-- What a run had produced, so closing the app mid-run does not lose it.
ALTER TABLE agent_runs ADD COLUMN partial TEXT NOT NULL DEFAULT '';

-- Per-project context controls (pinned files, excluded paths, layers), as JSON.
ALTER TABLE projects ADD COLUMN context_json TEXT NOT NULL DEFAULT '';

CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    acceptance TEXT NOT NULL DEFAULT '',
    role TEXT NOT NULL DEFAULT 'implement',
    priority INTEGER NOT NULL DEFAULT 2,
    depends_on TEXT NOT NULL DEFAULT '[]',
    state TEXT NOT NULL DEFAULT 'draft',
    isolated INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE activity_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    project_id TEXT,
    conversation_id TEXT,
    kind TEXT NOT NULL,
    summary TEXT NOT NULL
);

CREATE TABLE custom_clis (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    command TEXT NOT NULL,
    args_json TEXT NOT NULL DEFAULT '[]',
    models_json TEXT NOT NULL DEFAULT '[]'
);

ALTER TABLE api_endpoints ADD COLUMN options_json TEXT NOT NULL DEFAULT '';

CREATE VIRTUAL TABLE file_search USING fts5(project_id UNINDEXED, path, body);
CREATE TABLE file_search_meta (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    mtime INTEGER NOT NULL,
    PRIMARY KEY (project_id, path)
);
