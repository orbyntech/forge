-- #40: the last authenticator time step (unix seconds / 30) a user's code was
-- accepted for. A code works once: a step at or below this one is refused.
-- Kept in the database so a server restart does not forget it.
ALTER TABLE users ADD COLUMN totp_last_step BIGINT;
