//! Tests for the services commands.

use serde_json::json;

use crate::appspec::{self};

use super::*;

#[test]
fn the_only_node_is_picked_and_several_are_listed() {
    let names = [("s1".to_owned(), "lab-a".to_owned())].into();
    let one = json!({ "instances": [{ "server_id": "s1" }] });
    assert_eq!(only_node(&one, "web", &names).ok().as_deref(), Some("s1"));

    let two = json!({ "instances": [{ "server_id": "s1" }, { "server_id": "s2" }] });
    let e = only_node(&two, "web", &names).err().map(|e| e.message).unwrap_or_default();
    assert!(e.contains("lab-a, s2") && e.contains("--node"), "{e}");

    assert!(only_node(&json!({ "instances": [] }), "web", &names).is_err());
}

#[test]
fn a_delete_says_where_the_service_still_is() {
    let names = [("s1".to_owned(), "lab-a".to_owned()), ("s2".to_owned(), "lab-b".to_owned())].into();
    let on = |status: &str| json!({ "instances": [{ "server_id": "s1", "status": status }, { "server_id": "s2", "status": "pending" }] });
    let e = not_deletable(&on("deployed"), "web", &names).unwrap();
    assert_eq!(e.exit, crate::error::Exit::Conflict);
    assert_eq!(e.message, "web is still on lab-a; take it off first:\n  forge services remove web --node lab-a");
    assert!(not_deletable(&on("pending"), "web", &names).is_none());
    assert!(not_deletable(&json!({}), "web", &names).is_none());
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

    let mut adopted = v;
    adopted["adopted_from"] = json!("postgresql.service");
    assert_eq!(app_summary(&adopted, &names, &ns)["unit"], "postgresql.service");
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
