-- The CLI session a chat continues, and the context size it last reported.
ALTER TABLE conversations ADD COLUMN session_id TEXT NOT NULL DEFAULT '';
ALTER TABLE conversations ADD COLUMN session_provider TEXT NOT NULL DEFAULT '';
-- Last message the session has seen; anything else means the history moved on.
ALTER TABLE conversations ADD COLUMN session_upto TEXT NOT NULL DEFAULT '';
-- Hash of the instructions the session was given.
ALTER TABLE conversations ADD COLUMN session_sig TEXT NOT NULL DEFAULT '';
ALTER TABLE conversations ADD COLUMN context_tokens INTEGER NOT NULL DEFAULT 0;
ALTER TABLE conversations ADD COLUMN context_window INTEGER NOT NULL DEFAULT 0;
