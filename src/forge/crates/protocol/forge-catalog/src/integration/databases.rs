//! Integration notes for databases, caches and search engines.

use super::*;

/// Integration notes for a package id in this group.
pub(super) fn integration(id: &str) -> Option<Integration> {
    Some(match id {
        "postgresql" => Integration {
            role: "PostgreSQL server for service data. Forge generates the superuser password on the node.",
            exports: &[
                Export { name: "FORGE_PKG_POSTGRESQL_HOST", meaning: "Host to connect to", secret: false },
                Export { name: "FORGE_PKG_POSTGRESQL_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_POSTGRESQL_USER", meaning: "Superuser (postgres)", secret: false },
                Export { name: "FORGE_PKG_POSTGRESQL_PASSWORD", meaning: "Generated superuser password", secret: true },
                Export { name: "FORGE_PKG_POSTGRESQL_URL", meaning: "Full connection URL", secret: true },
            ],
            services: &["postgresql"],
            paths: &[
                ("/etc/postgresql/<version>/main", "configuration"),
                ("/var/lib/postgresql/<version>/main", "data"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "mariadb" => Integration {
            role: "MariaDB (MySQL compatible) for service data, with a generated admin user.",
            exports: &[
                Export { name: "FORGE_PKG_MARIADB_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_MARIADB_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_MARIADB_USER", meaning: "Admin user (forge_admin)", secret: false },
                Export { name: "FORGE_PKG_MARIADB_PASSWORD", meaning: "Generated admin password", secret: true },
            ],
            services: &["mariadb"],
            paths: &[
                ("/etc/mysql/mariadb.conf.d/90-forge.cnf", "Forge settings (bind, port)"),
                ("/var/lib/mysql", "data"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "mongodb" => Integration {
            role: "MongoDB document database with authentication enabled and a generated admin user.",
            exports: &[
                Export { name: "FORGE_PKG_MONGODB_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_MONGODB_USER", meaning: "Admin user (forge_admin)", secret: false },
                Export { name: "FORGE_PKG_MONGODB_PASSWORD", meaning: "Generated admin password", secret: true },
            ],
            services: &["mongod"],
            paths: &[("/etc/mongod.conf", "configuration"), ("/var/lib/mongodb", "data")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "redis" => Integration {
            role: "Redis for caching, queues and sessions, password protected.",
            exports: &[
                Export { name: "FORGE_PKG_REDIS_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_REDIS_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_REDIS_PASSWORD", meaning: "Generated password", secret: true },
                Export { name: "FORGE_PKG_REDIS_URL", meaning: "redis:// URL with the password", secret: true },
            ],
            services: &["redis-server"],
            paths: &[("/etc/redis/redis.conf", "configuration")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "sqlserver" => Integration {
            role: "Microsoft SQL Server in a container (needs Docker Engine and accepting the licence).",
            exports: &[
                Export { name: "FORGE_PKG_SQLSERVER_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_SQLSERVER_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_SQLSERVER_USER", meaning: "sa", secret: false },
                Export { name: "FORGE_PKG_SQLSERVER_SA_PASSWORD", meaning: "Generated sa password", secret: true },
            ],
            services: &["container forge-pkg-sqlserver"],
            paths: &[("/var/lib/forge/pkgs/sqlserver", "data (mounted at /var/opt/mssql)")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "mysql" => Integration {
            role: "MySQL Community Server for service data, with a generated admin user.",
            exports: &[
                Export { name: "FORGE_PKG_MYSQL_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_MYSQL_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_MYSQL_USER", meaning: "Admin user (forge_admin)", secret: false },
                Export { name: "FORGE_PKG_MYSQL_PASSWORD", meaning: "Generated password", secret: true },
            ],
            services: &["mysql / mysqld"],
            paths: &[
                ("/etc/mysql/mysql.conf.d/90-forge.cnf", "Forge settings (Debian)"),
                ("/etc/my.cnf.d/90-forge.cnf", "Forge settings (RHEL)"),
                ("/var/lib/mysql", "data"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "valkey" => Integration {
            role: "Valkey cache and broker, Redis-protocol compatible, password protected.",
            exports: &[
                Export { name: "FORGE_PKG_VALKEY_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_VALKEY_PORT", meaning: "Port", secret: false },
                Export { name: "FORGE_PKG_VALKEY_PASSWORD", meaning: "Generated password", secret: true },
                Export { name: "FORGE_PKG_VALKEY_URL", meaning: "redis:// connection URL", secret: true },
            ],
            services: &["valkey / valkey-server"],
            paths: &[("/etc/valkey/valkey.conf", "configuration")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "memcached" => Integration {
            role: "Memcached for caching sessions and query results.",
            exports: &[
                Export { name: "FORGE_PKG_MEMCACHED_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_MEMCACHED_PORT", meaning: "Port", secret: false },
            ],
            services: &["memcached"],
            paths: &[
                ("/etc/memcached.conf", "configuration (Debian)"),
                ("/etc/sysconfig/memcached", "configuration (RHEL)"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "clickhouse" => Integration {
            role: "ClickHouse for analytics; the default user gets a generated password.",
            exports: &[
                Export { name: "FORGE_PKG_CLICKHOUSE_HOST", meaning: "Host", secret: false },
                Export { name: "FORGE_PKG_CLICKHOUSE_PORT", meaning: "Native protocol port", secret: false },
                Export { name: "FORGE_PKG_CLICKHOUSE_HTTP_PORT", meaning: "HTTP port", secret: false },
                Export { name: "FORGE_PKG_CLICKHOUSE_USER", meaning: "User (default)", secret: false },
                Export { name: "FORGE_PKG_CLICKHOUSE_PASSWORD", meaning: "Generated password", secret: true },
            ],
            services: &["clickhouse-server"],
            paths: &[
                ("/etc/clickhouse-server/config.d/90-forge.xml", "listen address and ports"),
                ("/var/lib/clickhouse", "data"),
            ],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "influxdb" => Integration {
            role: "InfluxDB 2 for metrics and events, set up with an org, a bucket and an operator token.",
            exports: &[
                Export { name: "FORGE_PKG_INFLUXDB_URL", meaning: "API URL", secret: true },
                Export { name: "FORGE_PKG_INFLUXDB_ORG", meaning: "Organisation (forge)", secret: false },
                Export { name: "FORGE_PKG_INFLUXDB_BUCKET", meaning: "Bucket (default)", secret: false },
                Export { name: "FORGE_PKG_INFLUXDB_USER", meaning: "Admin user", secret: false },
                Export { name: "FORGE_PKG_INFLUXDB_PASSWORD", meaning: "Generated password", secret: true },
                Export { name: "FORGE_PKG_INFLUXDB_TOKEN", meaning: "Operator API token", secret: true },
            ],
            services: &["influxdb"],
            paths: &[("/etc/influxdb/config.toml", "configuration"), ("/var/lib/influxdb", "data")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "elasticsearch" => Integration {
            role: "Elasticsearch search and analytics, single node with TLS and the elastic user.",
            exports: &[
                Export { name: "FORGE_PKG_ELASTICSEARCH_URL", meaning: "HTTPS URL", secret: true },
                Export { name: "FORGE_PKG_ELASTICSEARCH_USER", meaning: "User (elastic)", secret: false },
                Export { name: "FORGE_PKG_ELASTICSEARCH_PASSWORD", meaning: "Generated password", secret: true },
                Export { name: "FORGE_PKG_ELASTICSEARCH_CA_CERT", meaning: "CA certificate to trust", secret: false },
            ],
            services: &["elasticsearch"],
            paths: &[("/etc/elasticsearch", "configuration"), ("/var/lib/elasticsearch", "data")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        "opensearch" => Integration {
            role: "OpenSearch search and analytics, single node with the security plugin.",
            exports: &[
                Export { name: "FORGE_PKG_OPENSEARCH_URL", meaning: "HTTPS URL", secret: true },
                Export { name: "FORGE_PKG_OPENSEARCH_USER", meaning: "User (admin)", secret: false },
                Export { name: "FORGE_PKG_OPENSEARCH_PASSWORD", meaning: "Generated password", secret: true },
            ],
            services: &["opensearch"],
            paths: &[("/etc/opensearch", "configuration"), ("/var/lib/opensearch", "data")],
            used_by: &["Services → package variables"],
            usage: DB_USAGE,
        },
        _ => return None,
    })
}
