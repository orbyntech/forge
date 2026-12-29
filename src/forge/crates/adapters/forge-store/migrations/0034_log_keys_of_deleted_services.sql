-- Log ingest keys go with their service. Keys of services that were deleted
-- before that belong to nothing and could not be removed any more.
DELETE FROM log_ingest_keys WHERE service_id NOT IN (SELECT id FROM services);
