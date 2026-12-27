-- The terminals people open through Forge and the commands they run there
-- (D-325).

-- `environments`: a JSON array of `{id, name}`.
CREATE TABLE terminal_sessions (
    id           TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    user_id      TEXT NOT NULL,
    person       TEXT NOT NULL,
    kind         TEXT NOT NULL,
    client       TEXT NOT NULL,
    server_id    TEXT NOT NULL,
    server_name  TEXT NOT NULL,
    login        TEXT NOT NULL,
    container    TEXT,
    service_id   TEXT,
    service_name TEXT,
    environments TEXT NOT NULL,
    recorded     BIGINT NOT NULL,
    started_at   BIGINT NOT NULL,
    ended_at     BIGINT
);
CREATE INDEX terminal_sessions_started ON terminal_sessions (started_at);

-- `at`: the node's time, never outside the session.
CREATE TABLE terminal_commands (
    id         TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES terminal_sessions (id) ON DELETE CASCADE,
    at         BIGINT NOT NULL,
    command    TEXT NOT NULL,
    directory  TEXT NOT NULL,
    account    TEXT NOT NULL,
    typed      BIGINT NOT NULL,
    truncated  BIGINT NOT NULL,
    skipped    BIGINT NOT NULL
);
CREATE INDEX terminal_commands_at ON terminal_commands (at);
CREATE INDEX terminal_commands_session ON terminal_commands (session_id, at);
