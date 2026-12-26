-- What the Live events panel shows (D-324): one row per job, updated in
-- place, and one per other event.

-- `body`: the event as the console gets it, as JSON. `visible_to`: a JSON
-- array of resources, every one of which a reader must be able to view.
-- `unfinished`: the id of a job that has not ended yet.
CREATE TABLE activity (
    id         TEXT PRIMARY KEY,
    at         BIGINT NOT NULL,
    background BIGINT NOT NULL,
    unfinished TEXT,
    body       TEXT NOT NULL,
    visible_to TEXT NOT NULL
);
CREATE INDEX activity_at ON activity (background, at);
CREATE INDEX activity_unfinished ON activity (unfinished);
