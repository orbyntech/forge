-- When each step of a rollout started and ended:
-- JSON `[{"started_at": <ms>, "finished_at": <ms or null>}]`, in the plan's
-- order. `[]` for deployments from before this migration.
ALTER TABLE deployments ADD COLUMN step_times TEXT NOT NULL DEFAULT '[]';
