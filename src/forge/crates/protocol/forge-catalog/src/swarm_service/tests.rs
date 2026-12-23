use serde_json::json;

use super::*;
use crate::apps::{AppSpec, Runtime};

const SVC: &str = "01900000-0000-7000-8000-000000000001";
const ENV: &str = "01900000-0000-7000-8000-000000000002";

fn app() -> AppSpec {
    serde_json::from_value(json!({
        "environment": "prod", "name": "web", "runtime": "container",
        "image": "nginx:1.27", "ports": ["8080:80", "9000:9000/udp"],
        "volumes": ["data:/var/lib/data", "/srv/conf:/etc/app:ro"],
        "env": [["MODE", "prod"]], "command": "nginx -g 'daemon off;'",
        "cpu_millis": 500, "memory_mb": 256,
        "healthcheck": {"command": "curl -f http://localhost/"}
    }))
    .unwrap()
}

fn def(s: &SwarmSettings) -> Result<ServiceDef, String> {
    service_def(&app(), s, SVC, ENV)
}

#[test]
fn a_container_service_becomes_a_swarm_service() {
    let s =
        SwarmSettings { replicas: 3, spread: vec!["node.labels.zone".into()], max_per_node: 2, ..Default::default() };
    let d = def(&s).unwrap();
    assert_eq!(d.bind_sources(), vec!["/srv/conf"]);
    let v = d.engine_spec();
    assert_eq!(v["Name"], "prod-web");
    assert_eq!(v["Labels"][MANAGED_LABEL], "true");
    assert_eq!(v["Labels"][SERVICE_ID_LABEL], SVC);
    let print = v["Labels"][SPEC_LABEL].as_str().unwrap().to_owned();
    assert_eq!(v["TaskTemplate"]["ContainerSpec"]["Labels"][SPEC_LABEL], print.as_str());
    assert_eq!(d.engine_spec()["Labels"][SPEC_LABEL], print.as_str(), "stable");
    assert_eq!(v["Mode"]["Replicated"]["Replicas"], 3);
    let c = &v["TaskTemplate"]["ContainerSpec"];
    assert_eq!(c["Image"], "nginx:1.27");
    assert_eq!(c["Env"][0], "MODE=prod");
    assert_eq!(c["Command"][0], "/bin/sh");
    assert_eq!(c["Mounts"][0]["Type"], "volume");
    assert_eq!(c["Mounts"][1]["Type"], "bind");
    assert_eq!(c["Mounts"][1]["ReadOnly"], true);
    assert_eq!(c["Healthcheck"]["Interval"], 30 * NANOS);
    assert!(c.get("CapabilityAdd").is_none() && c.get("Privileges").is_none());
    assert_eq!(v["TaskTemplate"]["Resources"]["Limits"]["NanoCPUs"], 500_000_000u64);
    assert_eq!(v["TaskTemplate"]["Placement"]["MaxReplicas"], 2);
    assert_eq!(v["TaskTemplate"]["Networks"][0]["Target"], "forge-net-01900000000070008000000000000002");
    assert_eq!(v["UpdateConfig"]["FailureAction"], "rollback");
    assert_eq!(v["EndpointSpec"]["Ports"][0]["PublishedPort"], 8080);
    assert_eq!(v["EndpointSpec"]["Ports"][1]["Protocol"], "udp");
}

#[test]
fn docker_names_are_readable_or_chosen() {
    let d = def(&SwarmSettings::default()).unwrap();
    assert_eq!(d.docker_name(), "prod-web");
    assert_eq!(d.engine_spec()["Name"], "prod-web");
    let mut chosen = SwarmSettings { name: "shop-db".into(), ..SwarmSettings::default() };
    let d = def(&chosen).unwrap();
    assert_eq!(d.docker_name(), "shop-db");
    let ports = d.ports.iter().map(|p| (p.service_port(), 20000)).collect();
    assert_eq!(d.into_slot("a", &ports).unwrap().docker_name(), "shop-db-a");
    chosen.name = "Shop DB".into();
    assert!(def(&chosen).is_err(), "names are lowercase letters, digits and -");
}

#[test]
fn names_come_from_ids_so_environments_never_collide() {
    assert_ne!(service_name(SVC, ""), service_name(ENV, ""));
    assert_eq!(service_name(SVC, "a"), "forge-01900000000070008000000000000001-a");
    assert_eq!(default_name("Prod", "Web API").as_deref(), Some("prod-web-api"));
    assert_eq!(default_name("prod", "pg_main..v2").as_deref(), Some("prod-pg-main-v2"));
    assert_eq!(default_name("", "__").as_deref(), None);
    assert!(default_name("e", &"x".repeat(200)).is_some_and(|n| n.len() == MAX_NAME));
    assert!(docker_name_ok("shop-db") && !docker_name_ok("Shop") && !docker_name_ok("-x") && !docker_name_ok("a_b"));
    assert!(id_ok(SVC));
    assert!(!id_ok("a-b-c"));
    assert!(!id_ok("../../etc/passwd-0000-0000-0000-00000000"));
}

#[test]
fn global_mode_and_host_ports() {
    let s = SwarmSettings { mode: ServiceMode::Global, publish: PublishMode::Host, ..Default::default() };
    let v = def(&s).unwrap().engine_spec();
    assert!(v["Mode"]["Global"].is_object());
    assert_eq!(v["EndpointSpec"]["Ports"][0]["PublishMode"], "host");
}

#[test]
fn protected_host_paths_never_become_binds() {
    for src in [
        "/",
        "/etc/cron.d",
        "/var/run",
        "/run/docker.sock",
        "/var/lib/docker",
        "/srv/../etc",
        "/root/.ssh",
        "/opt/forge",
    ] {
        let mut a = app();
        a.volumes = vec![format!("{src}:/x")];
        assert!(service_def(&a, &SwarmSettings::default(), SVC, ENV).is_err(), "{src}");
    }

    let mut a = app();
    a.volumes = vec!["/srv/data:relative".into()];
    assert!(service_def(&a, &SwarmSettings::default(), SVC, ENV).is_err(), "relative target");
}

#[test]
fn settings_and_fields_are_checked() {
    let bad = |s: SwarmSettings| def(&s).is_err();
    assert!(bad(SwarmSettings { constraints: vec!["rm -rf /".into()], ..Default::default() }));
    assert!(bad(SwarmSettings { constraints: vec!["node.labels.zone=a".into()], ..Default::default() }));
    assert!(!bad(SwarmSettings {
        constraints: vec!["node.labels.zone==a".into(), "node.role!=manager".into()],
        ..Default::default()
    }));
    assert!(bad(SwarmSettings { spread: vec!["zone".into()], ..Default::default() }));
    assert!(bad(SwarmSettings { replicas: 5000, ..Default::default() }));
    let mut native = app();
    native.runtime = Runtime::Systemd;
    assert!(service_def(&native, &SwarmSettings::default(), SVC, ENV).is_err());
    let mut forged = app();
    forged.labels = vec![("forge.service.id".into(), "other".into())];
    assert!(service_def(&forged, &SwarmSettings::default(), SVC, ENV).is_err(), "forge.* labels are reserved");
}

#[test]
fn definitions_are_closed() {
    let d = def(&SwarmSettings::default()).unwrap();
    let mut v = serde_json::to_value(&d).unwrap();
    v["privileged"] = json!(true);
    assert!(serde_json::from_value::<ServiceDef>(v).is_err());
    let dbg = format!("{d:?}");
    assert!(!dbg.contains("prod\""), "env values never print: {dbg}");
}

#[test]
fn settings_round_trip_with_defaults() {
    let s: SwarmSettings = serde_json::from_value(json!({"replicas": 2})).unwrap();
    assert_eq!(s.update.order, UpdateOrder::StartFirst);
    assert_eq!(s.restart.delay_secs, 5);
    assert!(serde_json::from_value::<SwarmSettings>(json!({"replica": 2})).is_err());
}

#[test]
fn slots_publish_their_own_ports() {
    let d = def(&SwarmSettings::default()).unwrap();
    let ports = std::collections::BTreeMap::from([(8080, 21000), (9000, 21001)]);
    let mut reserved = app();
    reserved.ports = vec!["21000:80".into()];
    assert!(service_def(&reserved, &SwarmSettings::default(), SVC, ENV).is_err(), "slot ports are Forge's");
    let a = d.clone().into_slot("a", &ports).unwrap();
    let v = a.engine_spec();
    assert_eq!(v["Name"], "prod-web-a");
    assert_eq!(v["Labels"][SLOT_LABEL], "a");
    assert_eq!(v["EndpointSpec"]["Ports"][0]["PublishedPort"], 21000);
    assert!(d.clone().into_slot("c", &ports).is_err());
    assert!(d.into_slot("b", &std::collections::BTreeMap::new()).is_err(), "every port needs a slot port");
}

#[test]
fn two_ports_of_one_container_port_keep_their_own_slot_ports() {
    let mut a = app();
    a.ports = vec!["8080:80".into(), "8081:80".into()];
    let ports = std::collections::BTreeMap::from([(8080, 21000), (8081, 21001)]);
    let d = service_def(&a, &SwarmSettings::default(), SVC, ENV).unwrap().into_slot("a", &ports).unwrap();
    assert_eq!(d.ports.iter().map(|p| p.published).collect::<Vec<_>>(), [Some(21000), Some(21001)]);
}

#[test]
fn a_port_on_one_address_is_refused() {
    let mut a = app();
    a.ports = vec!["127.0.0.1:8080:80".into()];
    let e = service_def(&a, &SwarmSettings::default(), SVC, ENV).unwrap_err();
    assert!(e.contains("127.0.0.1:8080:80") && e.contains("use `8080:80`"), "{e}");
    a.ports = vec!["0.0.0.0:8080:80".into()];
    assert_eq!(service_def(&a, &SwarmSettings::default(), SVC, ENV).unwrap().ports[0].published, Some(8080));
}

#[test]
fn ha_report_scores_the_checks() {
    let weak = ha_report(&SwarmSettings::default(), false, 1);
    assert!(weak.score < 50, "{weak:?}");
    let strong = SwarmSettings { replicas: 3, spread: vec!["node.labels.zone".into()], ..Default::default() };
    let r = ha_report(&strong, true, 3);
    assert_eq!(r.score, 100, "{r:?}");
    assert!(ha_report(&SwarmSettings { mode: ServiceMode::Global, ..Default::default() }, true, 3).checks[0].ok);
}
