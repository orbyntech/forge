-- #57: single-use password reset links sent by email. Only the SHA-256 of
-- the link's token is stored; a row is deleted when the link is used, when
-- the user's password changes, or once it has expired.
CREATE TABLE password_resets (
    token_hash TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    expires_at BIGINT NOT NULL
);

CREATE INDEX password_resets_user ON password_resets (user_id);
