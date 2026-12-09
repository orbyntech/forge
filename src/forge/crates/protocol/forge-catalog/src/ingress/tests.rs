//! Tests of the ingress profile model and its validation.

use serde_json::json;

use super::*;

fn edges(n: usize) -> Vec<Edge> {
    (0..n)
        .map(|i| Edge {
            server_id: format!("s{i}"),
            role: if i == 0 { EdgeRole::Primary } else { EdgeRole::Backup },
            public_ip: Some(format!("203.0.113.{}", 10 + i)),
        })
        .collect()
}

fn spec(mode: IngressMode, n: usize, vips: &[&str]) -> IngressSpec {
    IngressSpec {
        mode,
        edges: edges(n),
        failover: Failover::Vrrp,
        vrrp: Some(Vrrp {
            vips: vips.iter().map(|s| (*s).to_owned()).collect(),
            interface: "eth0".into(),
            router_id: 51,
        }),
        nginx: NginxSettings::default(),
        dns: None,
    }
}

#[test]
fn dns_follows_health_per_mode() {
    let mut s = spec(IngressMode::ActiveStandby, 3, &[]);
    s.failover = Failover::Dns;
    s.vrrp = None;
    assert_eq!(s.dns_addresses(|_| true), vec!["203.0.113.10"]);
    assert_eq!(s.dns_addresses(|id| id != "s0"), vec!["203.0.113.11"]);
    assert_eq!(s.dns_addresses(|_| false), vec!["203.0.113.10"], "nothing healthy: keep the primary");
    s.mode = IngressMode::ActiveActive;
    assert_eq!(s.dns_addresses(|id| id != "s1"), vec!["203.0.113.10", "203.0.113.12"]);
    assert_eq!(s.dns_addresses(|_| false).len(), 3);
    s.dns = Some(IngressDns { server_id: "dns1".into(), ttl: 60, auto_failover: true });
    s.validate().unwrap();
    s.edges[2].public_ip = None;
    assert!(s.validate().is_err(), "every edge needs a public IP for DNS");
}

#[test]
fn health_needs_three_checks_in_a_row() {
    let mut h = EdgeHealth::default();
    assert!(!h.observe(false, Some("refused".into()), 1));
    assert!(!h.observe(false, None, 2));
    assert!(!h.observe(true, None, 3), "a success resets the streak");
    assert!(!h.observe(false, None, 4));
    assert!(!h.observe(false, None, 5));
    assert!(h.observe(false, None, 6));
    assert!(!h.healthy);
    assert_eq!(h.since, 6);
    assert!(!h.observe(true, None, 7));
    assert!(!h.observe(true, None, 8));
    assert!(h.observe(true, None, 9));
    assert!(h.healthy && h.last_error.is_none());
}

#[test]
fn modes_are_validated() {
    assert!(spec(IngressMode::Standalone, 1, &[]).validate().is_ok());
    assert!(spec(IngressMode::Standalone, 2, &[]).validate().is_err());
    assert!(spec(IngressMode::ActiveStandby, 2, &["10.0.0.100"]).validate().is_ok());
    assert!(spec(IngressMode::ActiveStandby, 1, &["10.0.0.100"]).validate().is_err());
    assert!(spec(IngressMode::ActiveStandby, 2, &["10.0.0.100", "10.0.0.101"]).validate().is_err());
    assert!(spec(IngressMode::ActiveStandby, 2, &["10.0.0.300"]).validate().is_err());
    assert!(spec(IngressMode::ActiveActive, 2, &["10.0.0.100", "10.0.0.101"]).validate().is_ok());
    let mut dns = spec(IngressMode::ActiveActive, 3, &[]);
    dns.failover = Failover::Dns;
    dns.vrrp = None;
    assert!(dns.validate().is_ok());
    let mut two_primaries = spec(IngressMode::ActiveStandby, 2, &["10.0.0.100"]);
    two_primaries.edges[1].role = EdgeRole::Primary;
    assert!(two_primaries.validate().is_err());
}

#[test]
fn keepalived_priorities() {
    let s = spec(IngressMode::ActiveStandby, 2, &["10.0.0.100/24"]);
    let a = s.render_keepalived(0, "s3cret!xyz").unwrap();
    let b = s.render_keepalived(1, "s3cret!xyz").unwrap();
    assert!(a.contains("state MASTER") && a.contains("priority 150") && a.contains("auth_pass s3cretxy"));
    assert!(b.contains("state BACKUP") && b.contains("priority 130"));
    assert!(a.contains("10.0.0.100/24") && a.contains("virtual_router_id 51"));

    let aa = spec(IngressMode::ActiveActive, 2, &["10.0.0.100", "10.0.0.101"]);
    let e0 = aa.render_keepalived(0, "k").unwrap();
    let e1 = aa.render_keepalived(1, "k").unwrap();
    assert_eq!(e0.matches("state MASTER").count(), 1);
    assert_eq!(e1.matches("state MASTER").count(), 1);
    assert!(e0.contains("virtual_router_id 52"));
    assert!(spec(IngressMode::Standalone, 1, &[]).render_keepalived(0, "k").is_none());
}

#[test]
fn nginx_global_render_and_filters() {
    let mut n = NginxSettings {
        real_ip_from: vec!["10.0.0.0/8".into()],
        rate_limit: 20,
        access_log: "json".into(),
        ..Default::default()
    };
    n.validate().unwrap();
    let c = n.render();
    assert!(c.contains("set_real_ip_from 10.0.0.0/8;") && c.contains("rate=20r/s") && c.contains("forge_json"));
    n.custom = "load_module x.so;".into();
    assert!(n.validate().is_err());
    n.custom = String::new();
    n.real_ip_from = vec!["nope; evil".into()];
    assert!(n.validate().is_err());
}

#[test]
fn legacy_profiles_still_load() {
    let p: ClusterProfile = serde_json::from_value(serde_json::json!({
        "orchestrator": "swarm",
        "network": { "name": "forge-lab", "subnet": "10.42.1.0/24", "encrypted": false },
        "ingress": null
    }))
    .unwrap();
    assert_eq!(p, ClusterProfile::default());
    assert!(!serde_json::to_string(&p).unwrap().contains("orchestrator"));
}

#[test]
fn targets() {
    let addr = |id: &str| (id == "n1").then(|| "192.168.1.5".to_owned());
    assert_eq!(Target::Node { server_id: "n1".into(), port: 8080 }.resolve(addr).unwrap(), "192.168.1.5:8080");
    assert!(Target::Node { server_id: "n2".into(), port: 8080 }.resolve(addr).is_err());
    assert!(Target::App { service_id: "a".into(), port: 80 }.resolve(addr).is_err());
}

#[test]
fn sites_route_to_a_service_through_typed_targets() {
    let app = forge_core::ServiceId::new();
    let cfg = json!({ "targets": [{ "kind": "app", "service_id": app.to_string(), "port": 8080 }] });
    assert!(site_targets(&cfg, app));
    assert!(!site_targets(&cfg, forge_core::ServiceId::new()));
    assert!(!site_targets(&json!({}), app));
}
