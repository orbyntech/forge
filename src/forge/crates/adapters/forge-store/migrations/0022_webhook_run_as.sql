-- Deploy webhooks can run as a service account instead of the person who
-- created them. `run_as` is that account's user id; NULL keeps the old
-- behaviour (a delivery runs as `created_by`), so rows written before stay
-- valid. SQLite and Postgres run the same statement.

ALTER TABLE webhooks ADD COLUMN run_as TEXT;
