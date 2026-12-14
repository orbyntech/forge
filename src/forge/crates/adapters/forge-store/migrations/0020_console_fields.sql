-- Fields the redesigned console shows and edits. Every column is nullable
-- or has a default, so rows written before stay valid; SQLite and Postgres
-- run the same statements.

-- Environments: deploy new releases without a manual step (stored and shown;
-- the deploy pipeline does not read it yet).
ALTER TABLE environments ADD COLUMN auto_deploy BIGINT NOT NULL DEFAULT 0;

-- Clusters: where a cluster runs, free text.
ALTER TABLE clusters ADD COLUMN region TEXT;

-- Projects: who owns it (free text) and its palette colour name.
ALTER TABLE projects ADD COLUMN owner TEXT;
ALTER TABLE projects ADD COLUMN color TEXT;

-- Registries: the last sign-in check from the server.
ALTER TABLE registries ADD COLUMN last_status TEXT;
ALTER TABLE registries ADD COLUMN last_checked BIGINT;

-- Users: when the account last made an authenticated request (epoch ms,
-- written at most once a minute per session).
ALTER TABLE users ADD COLUMN last_active BIGINT;

-- Sessions: when and from where a session was last used. The address and
-- user agent are the client's own, recorded for the sessions list.
ALTER TABLE sessions ADD COLUMN last_seen BIGINT;
ALTER TABLE sessions ADD COLUMN user_agent TEXT;
ALTER TABLE sessions ADD COLUMN ip TEXT;
