-- Issue 5 (D-187): the one ingest key per service that Forge makes and puts
-- into the service's environment when the service asks for it
-- (`inject_log_key`). 1 = managed by Forge, 0 = made by a person.
ALTER TABLE log_ingest_keys ADD COLUMN managed BIGINT NOT NULL DEFAULT 0;
