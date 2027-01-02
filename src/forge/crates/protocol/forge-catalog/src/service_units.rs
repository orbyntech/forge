//! What runs behind an installed package: its service unit or container, so
//! a node can say whether it runs without running the recipe (D-352).
//!
//! The recipes name the same units; a test compares the two.

use crate::package::Package;

/// The systemd units `package` may run as, most specific first: which one
/// exists depends on the distribution. Empty for a package without a
/// service, such as a language runtime.
#[must_use]
pub fn service_units(package: &str, version: &str) -> Vec<String> {
    let fixed: &[&str] = match package {
        // `postgresql.service` on Debian only starts the clusters and stays
        // active when one of them ends, so the cluster's own unit is watched.
        "postgresql" => return vec![format!("postgresql@{version}-main"), format!("postgresql-{version}")],
        "php" => return vec![format!("php{version}-fpm"), format!("php{}-php-fpm", version.replace('.', ""))],
        "apache" => &["apache2", "httpd"],
        "caddy" => &["caddy"],
        "clickhouse" => &["clickhouse-server"],
        "docker" => &["docker"],
        "elasticsearch" => &["elasticsearch"],
        "gitlab-ce" => &["gitlab-runsvdir"],
        "grafana" => &["grafana-server"],
        "haproxy" => &["haproxy"],
        "influxdb" => &["influxdb"],
        "jenkins" => &["jenkins"],
        "keepalived" => &["keepalived"],
        "loki" => &["loki"],
        "mariadb" => &["mariadb"],
        "memcached" => &["memcached"],
        "mongodb" => &["mongod"],
        "mosquitto" => &["mosquitto"],
        "mysql" => &["mysql", "mysqld"],
        "nginx" => &["nginx"],
        "node-exporter" => &["prometheus-node-exporter", "node_exporter"],
        "opensearch" => &["opensearch"],
        "powerdns" => &["pdns"],
        "prometheus" => &["prometheus"],
        "rabbitmq" => &["rabbitmq-server"],
        "redis" => &["redis-server", "redis"],
        "tomcat" => &["tomcat10", "tomcat"],
        "valkey" => &["valkey-server", "valkey"],
        "zabbix-agent" => &["zabbix-agent2"],
        _ => &[],
    };

    fixed.iter().map(|u| (*u).to_owned()).collect()
}

/// The container a container package runs in.
#[must_use]
pub fn package_container(package: &str) -> Option<&'static str> {
    match package {
        "rustfs" => Some("forge-rustfs"),
        "sqlserver" => Some("forge-sqlserver"),
        _ => None,
    }
}

/// The Windows service `package` runs as.
#[must_use]
pub fn windows_service(package: &Package, version: &str) -> Option<String> {
    Some(package.winget_service.replace("{line}", version)).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value a recipe gives `name` for each distribution and version.
    fn assigned(recipe: &str, name: &str, version: &str) -> Vec<String> {
        recipe
            .split(['\n', ';', ')'])
            .filter_map(|part| part.trim().strip_prefix(name)?.strip_prefix('='))
            .map(|v| v.split('#').next().unwrap_or_default().trim().trim_matches('"'))
            .map(|v| v.replace("$VERSION", version).replace("$V2", &version.replace('.', "")))
            .filter(|v| !v.is_empty())
            .collect()
    }

    #[test]
    fn the_units_are_those_of_the_recipes() {
        for p in crate::CATALOG {
            let version = p.versions[0];
            let units = service_units(p.id, version);
            let named = assigned(p.recipe, "SERVICE", version);

            for unit in named.iter().filter(|u| !(p.id == "postgresql" && *u == "postgresql")) {
                assert!(units.contains(unit), "{}: the recipe runs {unit}, not one of {units:?}", p.id);
            }

            assert_eq!(units.is_empty(), named.is_empty(), "{}: {named:?} {units:?}", p.id);
            let container = assigned(p.recipe, "CONTAINER", version);
            assert_eq!(package_container(p.id), container.first().map(String::as_str), "{}", p.id);
        }
    }
}
