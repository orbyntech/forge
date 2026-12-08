use serde_json::json;

use crate::appspec::{self};

use super::*;

#[test]
fn the_only_node_is_picked_and_several_are_listed() {
    let one = json!({ "instances": [{ "server_id": "s1" }] });
    assert_eq!(only_node(&one, "web").ok().as_deref(), Some("s1"));

    let two = json!({ "instances": [{ "server_id": "s1" }, { "server_id": "s2" }] });
    let e = only_node(&two, "web").err().map(|e| e.message).unwrap_or_default();
    assert!(e.contains("s1, s2") && e.contains("--node"), "{e}");

    assert!(only_node(&json!({ "instances": [] }), "web").is_err());
}

#[test]
fn app_summary_names_nodes_and_hides_container_fields() {
    let v = json!({
        "id": "a1", "name": "xcweb", "runtime": "systemd", "environment_id": "n1",
        "spec": { "command": "python3 -m http.server 8080", "image": "", "volumes": [], "user": "", "listen_port": 8080 },
        "env": [{ "key": "A", "value": "1" }, { "key": "S", "secret": true }],
        "instances": [{ "server_id": "s1", "role": "active", "status": "deployed", "state": "active" }],
    });
    let names = [("s1".to_owned(), "lab-b".to_owned())].into_iter().collect();
    let ns = [("n1".to_owned(), "lab-test".to_owned())].into_iter().collect();
    let s = app_summary(&v, &names, &ns);
    assert_eq!(s["unit"], "forge-app-lab-test-xcweb.service");
    assert_eq!(s["folder"], "/srv/forge/apps/lab-test/xcweb");
    assert_eq!(s["user"], "lab-test-xcweb");
    assert_eq!(s["instances"][0]["node"], "lab-b");
    assert!(s["spec"].get("image").is_none() && s["spec"].get("user").is_none());
    assert_eq!(s["spec"]["listen_port"], 8080);
    assert_eq!(s["env"], json!(["A=1", "S=(secret)"]));
}

fn parse(args: &[&str]) -> ServicesCmd {
    use clap::Parser as _;

    match crate::Cli::try_parse_from(args).map(|c| c.cmd) {
        Ok(crate::Cmd::Services(c)) => *c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn create_takes_flags_a_file_or_both() {
    let ServicesCmd::Create { file, environment, name, flags, .. } = parse(&[
        "forge",
        "services",
        "create",
        "--environment",
        "shop-prod",
        "--name",
        "web",
        "--runtime",
        "container",
        "--image",
        "nginx:1.27",
        "--port",
        "8080:80",
        "--port",
        "8443:443",
        "--env",
        "MODE=prod",
        "--secret-env",
        "TOKEN",
        "--volume",
        "/srv/forge/apps/shop-prod/web/html:/usr/share/nginx/html:ro",
        "--restart",
        "false",
    ]) else {
        panic!("create")
    };

    assert_eq!((file, environment.as_deref(), name.as_deref()), (None, Some("shop-prod"), Some("web")));
    assert_eq!(flags.runtime, Some(appspec::Runtime::Container));
    assert_eq!(flags.ports, ["8080:80", "8443:443"]);
    assert_eq!((flags.env.len(), flags.secret_env.len(), flags.volumes.len()), (1, 1, 1));
    assert_eq!(flags.restart, Some(false));
    assert!(flags.any());

    // A file alone still works, and an unknown runtime is refused by the parser.
    let ServicesCmd::Create { file, flags, .. } = parse(&["forge", "services", "create", "--file", "app.json"]) else {
        panic!("create --file")
    };

    assert!(file.as_deref() == Some("app.json") && !flags.any());
    use clap::Parser as _;
    assert!(crate::Cli::try_parse_from(["forge", "services", "create", "--runtime", "vm"]).is_err());
}

#[test]
fn update_and_place_parse_their_flags() {
    let ServicesCmd::Update { app, file, flags, unset_env, .. } = parse(&[
        "forge",
        "services",
        "update",
        "web",
        "--image",
        "nginx:1.28",
        "--listen-port",
        "8080",
        "--unset-env",
        "OLD",
        "--yes",
    ]) else {
        panic!("update")
    };

    assert_eq!(
        (app.as_str(), file, flags.image.as_deref(), flags.listen_port),
        ("web", None, Some("nginx:1.28"), Some(8080))
    );
    assert_eq!(unset_env, ["OLD"]);

    let ServicesCmd::Place { node, standby, .. } =
        parse(&["forge", "services", "place", "web", "--node", "lab-b:active", "--node", "lab-c:standby", "--yes"])
    else {
        panic!("place")
    };

    assert_eq!((node, standby), (vec!["lab-b:active".to_owned(), "lab-c:standby".to_owned()], false));
}

#[test]
fn adopt_takes_a_container_an_environment_and_a_node() {
    let ServicesCmd::Adopt { container, environment, node, name, .. } =
        parse(&["forge", "services", "adopt", "--environment", "prod", "--node", "lab-c", "rustfs"])
    else {
        panic!("adopt")
    };

    assert_eq!(
        (container.as_deref(), environment.as_str(), node.as_str(), name),
        (Some("rustfs"), "prod", "lab-c", None)
    );

    let ServicesCmd::Adopt { container, unit, listen_port, .. } = parse(&[
        "forge",
        "services",
        "adopt",
        "--environment",
        "prod",
        "--node",
        "lab-c",
        "--unit",
        "postgresql.service",
        "--listen-port",
        "5432",
    ]) else {
        panic!("adopt --unit")
    };

    assert_eq!((container, unit.as_deref(), listen_port), (None, Some("postgresql.service"), Some(5432)));
}

#[test]
fn running_counts_the_state_the_node_reported() {
    let instances = [
        json!({ "status": "deployed", "state": "active" }),
        json!({ "status": "deployed", "state": "running" }),
        json!({ "status": "deployed", "state": null }),
        json!({ "status": "deployed", "state": "exited" }),
        json!({ "status": "pending" }),
    ];
    assert_eq!(running_count(&instances), 2);
    assert_eq!(running_count(&[]), 0);
}

#[test]
fn a_deploy_says_what_it_installs_first() {
    let started = json!([
        { "id": "j1", "kind": "package.action", "payload": { "package": "docker", "action": "install" } },
        { "id": "j2", "kind": "package.action", "payload": { "package": "docker", "action": "install" } },
        { "id": "j3", "kind": "app.action" },
    ]);
    let note = install_note(&started).unwrap_or_default();
    assert!(note.contains("(docker)") && note.contains("2 install job(s)"), "{note}");
    assert!(install_note(&json!([{ "id": "j3", "kind": "app.action" }])).is_none());
}

#[test]
fn job_ids_from_lists_and_single_jobs() {
    assert_eq!(job_ids(&json!([{ "id": "a" }, { "id": "b" }])), ["a", "b"]);
    assert_eq!(job_ids(&json!({ "id": "c" })), ["c"]);
    assert!(job_ids(&json!(null)).is_empty());
}

#[test]
fn watch_bodies_keep_their_wire_form() {
    assert_eq!(
        watch_body(15, Some("02:00-04:00".into())).ok(),
        Some(json!({ "interval_minutes": 15, "window": "02:00-04:00" }))
    );
    assert_eq!(watch_body(5, None).ok(), Some(json!({ "interval_minutes": 5, "window": null })));
}

#[test]
fn convert_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        convert_body(Some("shop".into()), Some(node.into()), true).ok(),
        Some(json!({ "name": "shop", "server_id": node, "dry_run": true }))
    );
    assert_eq!(convert_body(None, None, true).ok(), Some(json!({ "name": null, "server_id": null, "dry_run": true })));
    assert_eq!(
        convert_body(Some("shop".into()), Some(node.into()), false).ok(),
        Some(json!({ "name": "shop", "server_id": node }))
    );
    assert_eq!(convert_body(None, None, false).ok(), Some(json!({ "name": null, "server_id": null })));
}

#[test]
fn stack_down_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(down_body(true, Some(node.into())).ok(), Some(json!({ "volumes": true, "server_id": node })));
    assert_eq!(down_body(false, None).ok(), Some(json!({ "volumes": false, "server_id": null })));
}

#[test]
fn stack_service_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        stack_service_body(node.into(), "restart".into(), vec!["web".into(), "db".into()]).ok(),
        Some(json!({ "server_id": node, "action": "restart", "services": ["web", "db"] }))
    );
    assert_eq!(
        stack_service_body(node.into(), "pull".into(), Vec::new()).ok(),
        Some(json!({ "server_id": node, "action": "pull", "services": [] }))
    );
}
