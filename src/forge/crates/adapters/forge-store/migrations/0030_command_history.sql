-- What somebody sent as one command, where from, and how it ended (D-334).

-- The address the request came from.
ALTER TABLE terminal_sessions ADD COLUMN source_ip TEXT;
-- The command as it was sent, secrets masked and cut; the length and the
-- SHA-256 are of the whole of it.
ALTER TABLE terminal_sessions ADD COLUMN sent TEXT;
ALTER TABLE terminal_sessions ADD COLUMN sent_length BIGINT;
ALTER TABLE terminal_sessions ADD COLUMN sent_sha256 TEXT;
ALTER TABLE terminal_sessions ADD COLUMN sent_truncated BIGINT;
ALTER TABLE terminal_sessions ADD COLUMN tty BIGINT;
-- The login grant that covered it.
ALTER TABLE terminal_sessions ADD COLUMN login_grant TEXT;
-- How it ended.
ALTER TABLE terminal_sessions ADD COLUMN reason TEXT;
ALTER TABLE terminal_sessions ADD COLUMN exit_status BIGINT;
ALTER TABLE terminal_sessions ADD COLUMN bytes_in BIGINT;
ALTER TABLE terminal_sessions ADD COLUMN bytes_out BIGINT;
ALTER TABLE terminal_sessions ADD COLUMN stdin_sha256 TEXT;
