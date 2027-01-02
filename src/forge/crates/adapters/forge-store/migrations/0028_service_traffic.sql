-- Unhealthy copies leave the endpoints (D-330).

-- `take_out_unhealthy`: the service's switch. `apply_pending`: the held
-- copies changed and the endpoints were not applied since.
CREATE TABLE service_traffic (
    service_id         TEXT PRIMARY KEY REFERENCES services(id) ON DELETE CASCADE,
    take_out_unhealthy BIGINT NOT NULL,
    apply_pending      BIGINT NOT NULL
);

-- The copies that get no requests because their node reports them unhealthy.
CREATE TABLE service_traffic_holds (
    service_id TEXT NOT NULL REFERENCES services(id) ON DELETE CASCADE,
    server_id  TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    since      BIGINT NOT NULL,
    PRIMARY KEY (service_id, server_id)
);
