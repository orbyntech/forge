-- Deploy runs: every deploy that is not a release rollout (a manual or
-- webhook service deploy, a stack deploy, a tag watch's redeploy), so the
-- deployments feed and its counts cover every deploy. A run's state is read
-- from its jobs; it is never stored.
--
-- deploy_runs: one request that deployed a service or a stack. `source` is
-- `manual`, `webhook`, `stack` or `tag_watch`; exactly one of `service_id`
-- and `stack_id` is set. Deleted with its service or stack.
-- deploy_run_jobs: the jobs a run submitted, in order (`seq` from 0).

CREATE TABLE deploy_runs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    source TEXT NOT NULL,
    service_id TEXT,
    stack_id TEXT,
    created_by TEXT NOT NULL,
    created_at BIGINT NOT NULL
);

CREATE INDEX deploy_runs_workspace ON deploy_runs (workspace_id, created_at);
CREATE INDEX deploy_runs_service ON deploy_runs (service_id);
CREATE INDEX deploy_runs_stack ON deploy_runs (stack_id);

CREATE TABLE deploy_run_jobs (
    run_id TEXT NOT NULL,
    seq BIGINT NOT NULL,
    job_id TEXT NOT NULL,
    PRIMARY KEY (run_id, seq)
);
