-- Which accounts a person may use on which nodes (D-333).

-- Exactly one of `user_id` and `group_id` is set. `scope` is `<kind>:<id>`:
-- workspace, cluster, environment or server. `accounts` and `commands` are
-- JSON arrays of text.
CREATE TABLE login_grants (
    id              TEXT PRIMARY KEY,
    user_id         TEXT REFERENCES users (id) ON DELETE CASCADE,
    group_id        TEXT REFERENCES access_groups (id) ON DELETE CASCADE,
    scope           TEXT NOT NULL,
    accounts        TEXT NOT NULL,
    any_account     BIGINT NOT NULL,
    default_account TEXT,
    commands        TEXT NOT NULL,
    ssh_tunnel      BIGINT NOT NULL,
    expires_at      BIGINT,
    created_by      TEXT NOT NULL,
    created_at      BIGINT NOT NULL
);
CREATE INDEX login_grants_user ON login_grants (user_id);
CREATE INDEX login_grants_group ON login_grants (group_id);

-- What report-only mode let through and enforcement would refuse.
CREATE TABLE login_grant_findings (
    user_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    server_id TEXT NOT NULL REFERENCES servers (id) ON DELETE CASCADE,
    account   TEXT NOT NULL,
    reason    TEXT NOT NULL,
    count     BIGINT NOT NULL,
    first_at  BIGINT NOT NULL,
    last_at   BIGINT NOT NULL,
    PRIMARY KEY (user_id, server_id, account, reason)
);

-- An installation that already has people starts by reporting, so that the
-- update locks nobody out. A new one enforces.
INSERT INTO settings (key, value, updated_at)
SELECT 'remote_access.login_grants', 'report', 0 WHERE EXISTS (SELECT 1 FROM users);

-- Reading the command log gets its own permission. Whoever could read it
-- with `audit.read` keeps it.
UPDATE permission_profile_revisions
SET actions = REPLACE(actions, '"audit.read"', '"audit.read","remote.history"')
WHERE profile_id IN (SELECT id FROM permission_profiles WHERE builtin = 0);
UPDATE api_keys
SET restrictions = REPLACE(restrictions, '"audit.read"', '"audit.read","remote.history"')
WHERE restrictions IS NOT NULL;
