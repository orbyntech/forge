//! Integration notes for monitoring and CI/CD.

use super::*;

/// Integration notes for a package id in this group.
pub(super) fn integration(id: &str) -> Option<Integration> {
    Some(match id {
        "grafana" => Integration {
            role: "Grafana dashboards; add Prometheus, Loki or your databases as data sources.",
            exports: &[
                Export { name: "FORGE_PKG_GRAFANA_URL", meaning: "URL", secret: true },
                Export { name: "FORGE_PKG_GRAFANA_USER", meaning: "User (admin)", secret: false },
                Export { name: "FORGE_PKG_GRAFANA_PASSWORD", meaning: "Generated admin password", secret: true },
            ],
            services: &["grafana-server"],
            paths: &[("/etc/grafana/grafana.ini", "configuration"), ("/var/lib/grafana", "data")],
            used_by: &["Ingress endpoints → node target"],
            usage: SERVICE_USAGE,
        },
        "loki" => Integration {
            role: "Loki stores logs for Grafana; ship logs to it with Grafana Alloy or Promtail.",
            exports: &[Export { name: "FORGE_PKG_LOKI_URL", meaning: "Push and query URL", secret: true }],
            services: &["loki"],
            paths: &[("/etc/loki/config.yml", "configuration"), ("/var/lib/loki", "data")],
            used_by: &["Grafana data source"],
            usage: SERVICE_USAGE,
        },
        "prometheus" => Integration {
            role: "Prometheus collects metrics; add node exporters and app endpoints as scrape targets.",
            exports: &[
                Export { name: "FORGE_PKG_PROMETHEUS_URL", meaning: "URL", secret: true },
                Export { name: "FORGE_PKG_PROMETHEUS_CONFIG", meaning: "Configuration file", secret: false },
            ],
            services: &["prometheus"],
            paths: &[("/etc/prometheus/prometheus.yml", "scrape configuration"), ("/var/lib/prometheus", "data")],
            used_by: &["Grafana data source"],
            usage: SERVICE_USAGE,
        },
        "node-exporter" => Integration {
            role: "Host metrics (CPU, memory, disks, network) for Prometheus.",
            exports: &[Export { name: "FORGE_PKG_NODE_EXPORTER_URL", meaning: "Metrics URL", secret: true }],
            services: &["prometheus-node-exporter / node_exporter"],
            paths: &[],
            used_by: &["Prometheus scrape target"],
            usage: SERVICE_USAGE,
        },
        "zabbix-agent" => Integration {
            role: "Zabbix agent 2 so an existing Zabbix server monitors this node.",
            exports: &[
                Export { name: "FORGE_PKG_ZABBIX_AGENT_SERVER", meaning: "Zabbix server", secret: false },
                Export { name: "FORGE_PKG_ZABBIX_AGENT_HOSTNAME", meaning: "Host name reported", secret: false },
            ],
            services: &["zabbix-agent2"],
            paths: &[("/etc/zabbix/zabbix_agent2.conf", "configuration")],
            used_by: &["Your Zabbix server"],
            usage: SERVICE_USAGE,
        },
        "jenkins" => Integration {
            role: "Jenkins CI server; finish setup in its web wizard with the one-time password on the node.",
            exports: &[
                Export { name: "FORGE_PKG_JENKINS_URL", meaning: "URL", secret: true },
                Export {
                    name: "FORGE_PKG_JENKINS_INITIAL_ADMIN_PASSWORD_FILE",
                    meaning: "Setup wizard password file",
                    secret: false,
                },
            ],
            services: &["jenkins"],
            paths: &[("/var/lib/jenkins", "home")],
            used_by: &["Ingress endpoints → node target"],
            usage: SERVICE_USAGE,
        },
        "gitlab-ce" => Integration {
            role: "GitLab for Git hosting, CI/CD and a container registry, all in one package.",
            exports: &[
                Export { name: "FORGE_PKG_GITLAB_CE_URL", meaning: "External URL", secret: true },
                Export { name: "FORGE_PKG_GITLAB_CE_USER", meaning: "Admin (root)", secret: false },
                Export { name: "FORGE_PKG_GITLAB_CE_ROOT_PASSWORD", meaning: "Generated root password", secret: true },
            ],
            services: &["gitlab-runsvdir"],
            paths: &[("/etc/gitlab/gitlab.rb", "configuration"), ("/var/opt/gitlab", "data")],
            used_by: &["Ingress endpoints → node target"],
            usage: SERVICE_USAGE,
        },
        _ => return None,
    })
}
