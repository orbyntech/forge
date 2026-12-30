-- When the node reported `state`. `updated_at` also moves with Forge's own
-- writes, so an old state looked current after one of them.
ALTER TABLE service_instances ADD COLUMN observed_at BIGINT;
UPDATE service_instances SET observed_at = updated_at WHERE state IS NOT NULL;
ALTER TABLE installations ADD COLUMN observed_at BIGINT;
UPDATE installations SET observed_at = updated_at WHERE state IS NOT NULL;
