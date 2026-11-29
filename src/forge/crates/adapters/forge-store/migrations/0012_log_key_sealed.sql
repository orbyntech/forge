-- Lab gaps (D-185): log ingest keys are also kept sealed with the secrets
-- key, so admins can reveal them (MFA, audited). The hash stays the lookup;
-- keys made before this have no sealed copy and can only be replaced.
ALTER TABLE log_ingest_keys ADD COLUMN sealed TEXT;
