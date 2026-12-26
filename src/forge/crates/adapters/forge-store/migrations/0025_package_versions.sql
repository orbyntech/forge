-- The version catalog (D-323).

-- The tags of a container image, as JSON `[{"name", "digest", "published_at"}]`.
CREATE TABLE image_tags (
    image        TEXT PRIMARY KEY,
    tags         TEXT NOT NULL,
    checked_at   BIGINT,
    attempted_at BIGINT,
    error        TEXT
);

-- The builds a node's repositories offer for one channel of a package, as a
-- JSON array, newest first. `requested_by`: JSON of who the daily refresh
-- runs as.
CREATE TABLE node_package_builds (
    server_id    TEXT NOT NULL REFERENCES servers(id),
    package      TEXT NOT NULL,
    channel      TEXT NOT NULL,
    builds       TEXT NOT NULL,
    checked_at   BIGINT,
    attempted_at BIGINT,
    error        TEXT,
    requested_by TEXT,
    PRIMARY KEY (server_id, package, channel)
);
CREATE INDEX node_package_builds_package ON node_package_builds (package);

-- The update skipped or put off per installation, and the build before its
-- last update.
CREATE TABLE package_update_notices (
    installation_id TEXT PRIMARY KEY,
    skipped         TEXT,
    snoozed_until   BIGINT,
    previous        TEXT
);
