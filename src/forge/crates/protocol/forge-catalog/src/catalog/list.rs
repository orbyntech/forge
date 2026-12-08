//! The catalog in display order, the roadmap and lookup by id.

use super::{databases, operations, runtimes, system, web};
use crate::Package;

/// The full catalog, in display order.
pub static CATALOG: &[Package] = &[
    // ------------------------------------------------------------ runtimes
    runtimes::PHP,
    runtimes::PYTHON,
    runtimes::NODEJS,
    runtimes::JAVA,
    runtimes::DOTNET,
    runtimes::GO,
    // ------------------------------------------------------------ web
    web::NGINX,
    // ------------------------------------------------------------ databases
    databases::POSTGRESQL,
    databases::MARIADB,
    databases::REDIS,
    databases::MONGODB,
    databases::SQLSERVER,
    // ------------------------------------------------------------ storage
    system::RUSTFS,
    // ------------------------------------------------------------ containers
    system::DOCKER,
    // ------------------------------------------------------------ dns
    system::POWERDNS,
    // ------------------------------------------------------------ tools
    system::CERTBOT,
    system::KEEPALIVED,
    // ------------------------------------------------------------ more databases
    databases::MYSQL,
    databases::VALKEY,
    databases::MEMCACHED,
    databases::CLICKHOUSE,
    databases::INFLUXDB,
    databases::ELASTICSEARCH,
    databases::OPENSEARCH,
    // ------------------------------------------------------------ messaging
    operations::RABBITMQ,
    operations::MOSQUITTO,
    // ------------------------------------------------------------ more web
    web::APACHE,
    web::HAPROXY,
    web::CADDY,
    web::TOMCAT,
    // ------------------------------------------------------------ monitoring
    operations::GRAFANA,
    operations::LOKI,
    operations::PROMETHEUS,
    operations::NODE_EXPORTER,
    operations::ZABBIX_AGENT,
    // ------------------------------------------------------------ devops
    operations::JENKINS,
    operations::GITLAB_CE,
];

/// Integrations planned for the store, shown as "coming soon".
pub static ROADMAP: &[(&str, &str)] = &[
    ("GitHub", "Deploy from a repository on push; webhooks and deploy keys."),
    ("Google Cloud Storage", "Upload and sync backups and build artefacts."),
    ("S3 backup", "Scheduled database and volume backups to any S3 endpoint (incl. RustFS)."),
    ("Mail (SMTP relay)", "Outbound mail for services."),
    ("Traefik / YARP", "Alternative reverse proxies to Nginx."),
    ("Web service firewall", "ModSecurity / Coraza rules for Sites."),
    (".NET Framework", "Windows Server hosting via IIS."),
];

#[must_use]
pub fn find(id: &str) -> Option<&'static Package> {
    CATALOG.iter().find(|p| p.id == id)
}
