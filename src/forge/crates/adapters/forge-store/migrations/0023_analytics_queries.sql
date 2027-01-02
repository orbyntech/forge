-- Saved SQL queries on the analytics store (D-297). Shared by every
-- administrator who may query it; the audit log records who changed one.
CREATE TABLE analytics_queries (
    id         TEXT   PRIMARY KEY,
    name       TEXT   NOT NULL,
    query      TEXT   NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL
);
CREATE UNIQUE INDEX analytics_queries_name ON analytics_queries (name);
