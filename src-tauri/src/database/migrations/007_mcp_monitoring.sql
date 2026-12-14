ALTER TABLE mcp_servers ADD COLUMN blocked_tools_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE mcp_servers ADD COLUMN last_check_json TEXT NOT NULL DEFAULT '';
