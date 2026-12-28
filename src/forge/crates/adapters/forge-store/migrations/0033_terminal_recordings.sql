-- Recordings of terminals (D-337). The content is a file, encrypted. No
-- references: a deleted node or person must not hide a recording that is
-- still on disk.
CREATE TABLE terminal_recordings (
    session      TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    server_id    TEXT NOT NULL,
    started_at   BIGINT NOT NULL,
    ended_at     BIGINT,
    bytes        BIGINT NOT NULL,
    parts        BIGINT NOT NULL,
    cut          TEXT,
    expires_at   BIGINT NOT NULL
);
CREATE INDEX terminal_recordings_expiry ON terminal_recordings (expires_at);

-- Whether the output of a command that matches is kept.
ALTER TABLE remote_rules ADD COLUMN keep_output BIGINT NOT NULL DEFAULT 0;
