-- The images a stack's part on a node was last deployed with, resolved
-- (`.env` applied, tag-watch pins included) as a JSON array. NULL for parts
-- deployed before this column existed: readers fall back to the stack's
-- current `.env`.
ALTER TABLE stack_nodes ADD COLUMN images TEXT;
