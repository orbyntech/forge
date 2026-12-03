-- An agent's own key for a change it asked for (D-212): asking again with
-- the same key on the same connection returns the first request instead of
-- queuing a second one. NULL (no key, and every existing row) never
-- conflicts: both SQLite and PostgreSQL treat NULLs as distinct here.
ALTER TABLE approvals ADD COLUMN operation_key TEXT;
CREATE UNIQUE INDEX approvals_operation_key ON approvals (connection_id, operation_key);
