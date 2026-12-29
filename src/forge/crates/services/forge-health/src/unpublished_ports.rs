//! Checks that ask a port of the node which their container does not publish.

use forge_catalog::health::{HealthPolicy, Probe, workload_host};
use forge_catalog::names::{PublishedPort, published_port};
use serde_json::Value;

/// One line per enabled check that asks a port of the node the container of
/// `spec` does not publish: nothing answers, or another program does and
/// the check says nothing about this service.
#[must_use]
pub fn unpublished_ports(spec: &Value, policy: &HealthPolicy) -> Vec<String> {
    let published: Vec<PublishedPort> = spec["ports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(published_port)
        .filter(|p| p.proto == "tcp")
        .collect();

    policy
        .checks()
        .filter(|(_, c)| c.enabled)
        .filter_map(|(purpose, c)| {
            let port = match &c.probe {
                Probe::Http(h) if h.targets_workload() => h.port,
                Probe::Tcp(t) if workload_host(&t.host) => t.port,
                _ => return None,
            };

            if published.iter().any(|p| p.port == port) {
                return None;
            }

            let hint = match published.iter().find(|p| p.target == port) {
                Some(p) => format!("Port {port} of the container is port {} on the node: use that", p.port),
                None => format!("Publish port {port}, or check a port the service publishes"),
            };

            Some(format!(
                "the {} check `{}` asks port {port} of the node, which this service does not publish, so another \
                 program may answer. {hint}",
                purpose.as_str(),
                c.name
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn lines(ports: &[&str], checks: Value) -> Vec<String> {
        let policy: HealthPolicy = serde_json::from_value(json!({ "readiness": checks })).unwrap();

        unpublished_ports(&json!({ "ports": ports }), &policy)
    }

    #[test]
    fn a_check_of_the_containers_own_port_names_the_nodes() {
        let http = |port: u16| json!([{ "name": "web", "probe": { "type": "http", "port": port, "path": "/" } }]);

        let said = lines(&["8080:80"], http(80));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("readiness check `web`") && said[0].contains("is port 8080 on the node"), "{said:?}");
        assert!(lines(&["8080:80"], http(8080)).is_empty());
        assert!(lines(&["192.0.2.10:8080:80"], http(8080)).is_empty());

        let none = lines(&["8080:80/udp"], http(8080));
        assert!(none[0].contains("Publish port 8080"), "UDP does not answer HTTP: {none:?}");
    }

    #[test]
    fn other_hosts_other_probes_and_checks_that_are_off_are_left_alone() {
        let checks = json!([
            { "name": "off", "enabled": false, "probe": { "type": "tcp", "port": 80 } },
            { "name": "far", "probe": { "type": "tcp", "host": "db.example.com", "port": 5432, "allow_remote_host": true } },
            { "name": "inside", "probe": { "type": "exec", "argv": ["/bin/true"] } },
        ]);

        assert!(lines(&[], checks).is_empty());
    }
}
