-- The projects and environments an AI connection is limited to (D-211), as
-- JSON: {"projects": [...], "environments": [...]}. NULL, the value of every
-- existing connection, keeps the connection's reach unchanged: everything
-- its person can reach. Scopes are only ever narrowed by a new consent.
ALTER TABLE agent_connections ADD COLUMN scope TEXT;
