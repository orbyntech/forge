-- The client address of the HTTP request behind an audit entry (the
-- connection's peer, or the forwarded client behind a trusted proxy). NULL
-- for entries the system writes itself and for entries written before this
-- column existed. Covered by the entry hash when set.
ALTER TABLE audit_log ADD COLUMN source_ip TEXT;

-- The jobs list filters and pages by creation time across workspaces, and
-- by the resource a job acts on.
CREATE INDEX jobs_created ON jobs (created_at);
CREATE INDEX jobs_resource ON jobs (resource, created_at);

-- The deployments feed and its statistics read a workspace's deployments
-- by creation time.
CREATE INDEX deployments_workspace ON deployments (workspace_id, created_at);
