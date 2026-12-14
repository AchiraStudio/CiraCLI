ALTER TABLE conversations ADD COLUMN role TEXT NOT NULL DEFAULT '';
ALTER TABLE conversations ADD COLUMN workdir TEXT NOT NULL DEFAULT '';
ALTER TABLE conversations ADD COLUMN base_ref TEXT NOT NULL DEFAULT '';
CREATE TABLE api_endpoints (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    base_url TEXT NOT NULL,
    models_json TEXT NOT NULL DEFAULT '[]'
);
