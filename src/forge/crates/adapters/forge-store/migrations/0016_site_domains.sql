-- Domains served by sites, one row per (workspace, domain), so two sites of a
-- workspace can never claim the same domain (D-203). `domain` is lower case
-- without a trailing dot. Rows are written with the site in one transaction;
-- existing sites are claimed at startup, reporting any earlier conflicts.
CREATE TABLE site_domains (
    workspace_id TEXT NOT NULL,
    domain       TEXT NOT NULL,
    site_id      TEXT NOT NULL REFERENCES sites (id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX site_domains_ws_domain ON site_domains (workspace_id, domain);
CREATE INDEX site_domains_site ON site_domains (site_id);
