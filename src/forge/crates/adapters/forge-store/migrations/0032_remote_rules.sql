-- Rules for commands, approvals and break-glass (D-336).

-- `who`, `accounts`, `hours` and `matches` are JSON.
CREATE TABLE remote_rules (
    id             TEXT PRIMARY KEY,
    workspace_id   TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name           TEXT NOT NULL,
    enabled        BIGINT NOT NULL,
    scope          TEXT NOT NULL,
    protected_only BIGINT NOT NULL,
    who            TEXT NOT NULL,
    accounts       TEXT NOT NULL,
    hours          TEXT,
    matches        TEXT NOT NULL,
    result         TEXT NOT NULL,
    approvers      BIGINT NOT NULL,
    approver_group TEXT REFERENCES access_groups (id),
    created_by     TEXT NOT NULL,
    created_at     BIGINT NOT NULL,
    updated_at     BIGINT NOT NULL
);
CREATE INDEX remote_rules_workspace ON remote_rules (workspace_id);

-- What waits for other people. `fingerprint` is over everything that was
-- asked for, so that a changed command is another request.
CREATE TABLE remote_requests (
    id             TEXT PRIMARY KEY,
    workspace_id   TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    requester_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind           TEXT NOT NULL,
    server_id      TEXT REFERENCES servers (id) ON DELETE CASCADE,
    account        TEXT NOT NULL,
    container      TEXT,
    command_sha256 TEXT,
    stdin_sha256   TEXT,
    stdin_bytes    BIGINT NOT NULL,
    tty            BIGINT NOT NULL,
    minutes        BIGINT,
    assignment_id  TEXT,
    fingerprint    TEXT NOT NULL,
    command        TEXT,
    reason         TEXT,
    needs          TEXT NOT NULL,
    status         TEXT NOT NULL,
    created_at     BIGINT NOT NULL,
    expires_at     BIGINT NOT NULL,
    settled_at     BIGINT,
    used_at        BIGINT,
    session        TEXT
);
CREATE INDEX remote_requests_fingerprint ON remote_requests (fingerprint, status);
CREATE INDEX remote_requests_status ON remote_requests (status, created_at);
CREATE INDEX remote_requests_requester ON remote_requests (requester_id, created_at);

-- Each person decides once.
CREATE TABLE remote_decisions (
    request_id  TEXT NOT NULL REFERENCES remote_requests (id) ON DELETE CASCADE,
    approver_id TEXT NOT NULL,
    approve     BIGINT NOT NULL,
    note        TEXT,
    at          BIGINT NOT NULL,
    PRIMARY KEY (request_id, approver_id)
);

-- Break-glass stays open until somebody else reviewed it. No references: a
-- deleted person or node must not take the entry with it.
CREATE TABLE break_glass_reviews (
    session      TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    server_id    TEXT NOT NULL,
    user_id      TEXT NOT NULL,
    account      TEXT NOT NULL,
    kind         TEXT NOT NULL,
    command      TEXT,
    reason       TEXT NOT NULL,
    at           BIGINT NOT NULL,
    reviewed_by  TEXT,
    reviewed_at  BIGINT,
    note         TEXT
);
CREATE INDEX break_glass_reviews_open ON break_glass_reviews (reviewed_at, at);

-- The approval that a session used.
ALTER TABLE terminal_sessions ADD COLUMN approval_id TEXT;
