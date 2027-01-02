//! A container service's published ports, as Docker's create call takes them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

/// `ExposedPorts` and `HostConfig.PortBindings` for `[ip:]host:container[/udp]`
/// entries. A container port keeps every binding listed for it.
pub(super) fn port_bindings(ports: &[String]) -> (Value, Value) {
    let mut by_port: BTreeMap<String, Vec<(&str, &str)>> = BTreeMap::new();

    for p in ports {
        let (body, proto) = p.split_once('/').unwrap_or((p, "tcp"));
        let parts: Vec<&str> = body.split(':').collect();
        let (ip, host, ctr) = match parts.as_slice() {
            [h, c] => ("", *h, *c),
            [ip, h, c] => (*ip, *h, *c),
            _ => continue,
        };

        add(by_port.entry(format!("{ctr}/{proto}")).or_default(), ip, host);
    }

    let exposed = by_port.keys().map(|k| (k.clone(), json!({}))).collect();
    let bindings = by_port
        .into_iter()
        .map(|(k, list)| {
            let list = list.into_iter().map(|(ip, host)| json!({ "HostIp": ip, "HostPort": host })).collect();
            (k, Value::Array(list))
        })
        .collect();

    (Value::Object(exposed), Value::Object(bindings))
}

/// Adds a binding unless the list covers it. Docker refuses to bind one host
/// port twice, so all addresses replace the single ones they include.
fn add<'a>(list: &mut Vec<(&'a str, &'a str)>, ip: &'a str, host: &'a str) {
    let every = |ip: &str| matches!(ip, "" | "0.0.0.0");

    if list.iter().any(|(i, h)| *h == host && (every(i) || *i == ip)) {
        return;
    }

    if every(ip) {
        list.retain(|(_, h)| *h != host);
    }

    list.push((ip, host));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(ports: &[&str]) -> (Value, Value) {
        port_bindings(&ports.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn two_addresses_for_one_container_port_are_both_bound() {
        let (exposed, b) = of(&["127.0.0.1:37249:8080", "192.0.2.10:37249:8080"]);
        assert_eq!(exposed, json!({ "8080/tcp": {} }));
        assert_eq!(
            b,
            json!({ "8080/tcp": [
                { "HostIp": "127.0.0.1", "HostPort": "37249" },
                { "HostIp": "192.0.2.10", "HostPort": "37249" },
            ] })
        );
    }

    #[test]
    fn two_host_ports_for_one_container_port_are_both_bound() {
        let (_, b) = of(&["8080:80", "8081:80"]);
        assert_eq!(
            b,
            json!({ "80/tcp": [{ "HostIp": "", "HostPort": "8080" }, { "HostIp": "", "HostPort": "8081" }] })
        );
    }

    #[test]
    fn tcp_and_udp_stay_separate() {
        let (exposed, b) = of(&["53:53", "53:53/udp"]);
        assert_eq!(exposed, json!({ "53/tcp": {}, "53/udp": {} }));
        assert_eq!(
            b,
            json!({
                "53/tcp": [{ "HostIp": "", "HostPort": "53" }],
                "53/udp": [{ "HostIp": "", "HostPort": "53" }],
            })
        );
    }

    #[test]
    fn a_single_mapping_is_unchanged() {
        let (exposed, b) = of(&["127.0.0.1:9000:9001"]);
        assert_eq!(exposed, json!({ "9001/tcp": {} }));
        assert_eq!(b, json!({ "9001/tcp": [{ "HostIp": "127.0.0.1", "HostPort": "9000" }] }));
        assert_eq!(of(&[]), (json!({}), json!({})));
    }

    #[test]
    fn overlapping_entries_are_bound_once() {
        let once = json!({ "80/tcp": [{ "HostIp": "", "HostPort": "8080" }] });
        assert_eq!(of(&["8080:80", "8080:80/tcp"]).1, once);
        assert_eq!(of(&["8080:80", "127.0.0.1:8080:80"]).1, once);
        assert_eq!(of(&["127.0.0.1:8080:80", "192.0.2.10:8080:80", "8080:80"]).1, once);
    }
}
