CREATE TABLE projects (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    root           TEXT NOT NULL UNIQUE,
    pinned         INTEGER NOT NULL DEFAULT 0,
    is_git         INTEGER NOT NULL DEFAULT 0,
    instructions   TEXT NOT NULL DEFAULT '',
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_opened_at TEXT
);

CREATE TABLE terminal_sessions (
    id         TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
    cwd        TEXT NOT NULL,
    shell      TEXT NOT NULL,
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ended_at   TEXT,
    exit_code  INTEGER
);
