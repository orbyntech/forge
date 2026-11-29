-- One managed ingest key per service (D-187): two deploys that start at
-- once can't each make one; the second reuses the first's.
CREATE UNIQUE INDEX log_ingest_keys_one_managed ON log_ingest_keys (service_id) WHERE managed = 1;
