-- The id of an adopted service's container (D-180), learnt from the node's
-- pushes. The container is matched by this id first, then by name; a new
-- id under the same name is a replaced container and is recorded.
ALTER TABLE services ADD COLUMN adopted_id TEXT;
