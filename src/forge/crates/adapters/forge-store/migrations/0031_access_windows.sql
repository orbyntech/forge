-- The hours in which an assignment grants anything (D-335): an
-- `AccessWindow` as JSON. NULL: always.
ALTER TABLE profile_assignments ADD COLUMN open_hours TEXT;
ALTER TABLE group_assignments ADD COLUMN open_hours TEXT;
