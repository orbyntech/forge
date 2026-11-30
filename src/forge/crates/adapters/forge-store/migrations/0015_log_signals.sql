-- Log signals: a user's named, saved log filters ("signals" in Seq).
-- Personal: a user only reads and writes their own. The filter is JSON
-- (services, nodes, levels, source, container, stack, search text).
-- Deleting the user deletes their signals.
CREATE TABLE log_signals (
    id         TEXT   PRIMARY KEY,
    user_id    TEXT   NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT   NOT NULL,
    filter     TEXT   NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);
CREATE UNIQUE INDEX log_signals_user_name ON log_signals (user_id, name);
