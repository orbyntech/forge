//! Integration notes for storage, containers, DNS and messaging.

use super::*;

/// Integration notes for a package id in this group.
pub(super) fn integration(id: &str) -> Option<Integration> {
    Some(match id {
        "rustfs" => Integration {
            role: "S3-compatible object storage in a container, for uploads, backups and artefacts.",
            exports: &[
                Export { name: "FORGE_PKG_RUSTFS_ENDPOINT", meaning: "S3 endpoint URL", secret: false },
                Export { name: "FORGE_PKG_RUSTFS_ACCESS_KEY", meaning: "Generated access key", secret: true },
                Export { name: "FORGE_PKG_RUSTFS_SECRET_KEY", meaning: "Generated secret key", secret: true },
            ],
            services: &["container forge-pkg-rustfs"],
            paths: &[("/var/lib/forge/pkgs/rustfs", "objects (mounted at /data)")],
            used_by: &["Services → package variables"],
            usage: &[
                "Install it, select it under Package variables, and point your S3 client at the endpoint with the keys.",
            ],
        },
        "docker" => Integration {
            role: "Docker Engine: required for container services, containerised packages and the Containers tab of a node.",
            exports: &[
                Export { name: "FORGE_PKG_DOCKER_BIN", meaning: "Path of docker", secret: false },
                Export { name: "FORGE_PKG_DOCKER_SOCKET", meaning: "Engine socket", secret: false },
            ],
            services: &["docker"],
            paths: &[
                ("/var/lib/docker", "images, containers and volumes"),
                ("/var/run/docker.sock", "API socket (root only)"),
            ],
            used_by: &["Services (container type)", "Node → Containers", "SQL Server, RustFS"],
            usage: &[
                "Install it before deploying container services to a node; Forge talks to the engine through the root helper.",
            ],
        },
        "powerdns" => Integration {
            role: "Authoritative DNS server behind Forge's DNS page: zones and records for your domains, and records published by Ingress endpoints.",
            exports: &[
                Export { name: "FORGE_PKG_POWERDNS_API_URL", meaning: "HTTP API URL", secret: false },
                Export { name: "FORGE_PKG_POWERDNS_API_KEY", meaning: "Generated API key", secret: true },
            ],
            services: &["pdns"],
            paths: &[
                ("/etc/powerdns/pdns.d/90-forge.conf", "Forge settings"),
                ("/var/lib/forge/pkgs/powerdns/pdns.sqlite3", "zones and records"),
            ],
            used_by: &["DNS page (zones, records, name servers)", "Ingress endpoints → publish DNS"],
            usage: &["Install it on the node(s) that serve DNS, then manage zones on the DNS page."],
        },
        "rabbitmq" => Integration {
            role: "RabbitMQ message broker with the management UI and a generated admin user.",
            exports: &[
                Export { name: "FORGE_PKG_RABBITMQ_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_RABBITMQ_PORT", meaning: "AMQP port", secret: false },
                Export { name: "FORGE_PKG_RABBITMQ_USER", meaning: "User (forge_admin)", secret: false },
                Export { name: "FORGE_PKG_RABBITMQ_PASSWORD", meaning: "Generated password", secret: true },
                Export { name: "FORGE_PKG_RABBITMQ_URL", meaning: "amqp:// URL", secret: true },
                Export { name: "FORGE_PKG_RABBITMQ_UI", meaning: "Management UI", secret: false },
            ],
            services: &["rabbitmq-server"],
            paths: &[("/etc/rabbitmq/rabbitmq.conf", "configuration"), ("/var/lib/rabbitmq", "data")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "mosquitto" => Integration {
            role: "MQTT broker for devices and services; anonymous access is off.",
            exports: &[
                Export { name: "FORGE_PKG_MOSQUITTO_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_MOSQUITTO_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_MOSQUITTO_USER", meaning: "User (forge)", secret: false },
                Export { name: "FORGE_PKG_MOSQUITTO_PASSWORD", meaning: "Generated password", secret: true },
            ],
            services: &["mosquitto"],
            paths: &[
                ("/etc/mosquitto/conf.d/90-forge.conf", "listener and auth"),
                ("/etc/mosquitto/forge.passwd", "password file"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        _ => return None,
    })
}
