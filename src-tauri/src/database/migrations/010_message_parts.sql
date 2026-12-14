-- A reply's text and tool steps in order, as JSON.
ALTER TABLE messages ADD COLUMN parts TEXT NOT NULL DEFAULT '';
