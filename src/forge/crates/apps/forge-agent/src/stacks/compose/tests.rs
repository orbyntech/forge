use serde_json::json;

use super::*;
use crate::error::seen;

#[test]
fn compose_versions_parse_and_gw_priority_is_found() {
    assert_eq!(parse_version("2.33.1\n"), Some((2, 33, 1)));
    assert_eq!(parse_version("v2.29.7-desktop.1"), Some((2, 29, 7)));
    assert_eq!(parse_version("2.40"), Some((2, 40, 0)));
    assert_eq!(parse_version("unknown"), None);
    assert!(parse_version("2.32.4").is_some_and(|v| v < GW_PRIORITY_COMPOSE));

    let mesh = serde_json::json!({ "services": { "a": { "networks": { "forge-mesh": { "gw_priority": -1 } } } } });
    let plain = serde_json::json!({ "services": { "a": { "networks": ["default"] } } });
    assert!(uses_gw_priority(&mesh) && !uses_gw_priority(&plain));
}

#[test]
fn compose_error_keeps_the_reason_not_the_progress() {
    let mut err = String::new();

    for i in 0..60 {
        err.push_str(&format!(" {i:012x} Extracting 1B\n"));
    }

    err.push_str(" Container p-web-1 Started \n Container p-web-1 Waiting \ncontainer p-web-1 is unhealthy\n");
    assert_eq!(compose_error(&err), "container p-web-1 is unhealthy");
    let only_progress = " Network p_default Creating \n Network p_default Created \n";
    assert!(compose_error(only_progress).contains("Network p_default Created"));
}

#[test]
fn ps_output_parses_both_formats() {
    let lines = "{\"Service\":\"web\",\"Name\":\"p-web-1\",\"State\":\"running\",\"Health\":\"healthy\"}\n{\"Service\":\"db\",\"State\":\"exited\",\"ExitCode\":1}\n";
    let v = parse_ps(lines);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0]["service"], "web");
    assert_eq!(v[0]["health"], "healthy");
    assert_eq!(v[1]["exit_code"], 1);
    let arr = "[{\"Service\":\"web\",\"State\":\"running\"}]";
    assert_eq!(parse_ps(arr)[0]["state"], "running");
    assert!(parse_ps("").is_empty());
}

#[test]
fn ps_rows_get_replica_number_and_mesh_address() {
    let mut rows = parse_ps("{\"Service\":\"api\",\"Name\":\"p-api-2\"}\n{\"Service\":\"db\",\"Name\":\"p-db-1\"}");
    let containers = json!([
        { "Names": ["/p-api-2"], "Labels": { "com.docker.compose.container-number": "2" },
          "NetworkSettings": { "Networks": {
              "p_default": { "IPAddress": "172.18.0.3" },
              "forge-forgea1b2c3": { "IPAddress": "10.64.12.4" } } } },
        { "Names": ["/p-db-1"], "Labels": { "com.docker.compose.container-number": "1" },
          "NetworkSettings": { "Networks": { "p_default": { "IPAddress": "172.18.0.2" } } } },
    ]);
    add_mesh_addresses(&mut rows, &containers);

    assert_eq!(rows[0]["number"], 2);
    assert_eq!(rows[0]["mesh_ip"], "10.64.12.4");
    assert_eq!(rows[1]["number"], 1);
    assert!(rows[1].get("mesh_ip").is_none());
}

#[test]
fn start_time_comes_from_inspect_and_zero_time_is_none() {
    let started = json!({ "State": { "StartedAt": "2026-01-01T00:00:01.250000000Z" } });
    assert_eq!(started_at_ms(&started), Some(1_767_225_601_250));
    assert_eq!(started_at_ms(&json!({ "State": { "StartedAt": "0001-01-01T00:00:00Z" } })), None);
    assert_eq!(started_at_ms(&json!({})), None);
}

#[test]
fn states_group_by_stack_with_health_and_mesh_address() {
    let list = json!([
        { "Names": ["/p-api-1"], "State": "running", "Status": "Up 2 minutes (healthy)",
          "Labels": { "forge.stack": "prod/orders", "com.docker.compose.service": "api",
                      "com.docker.compose.container-number": "1" },
          "NetworkSettings": { "Networks": { "forge-forgea1b2c3": { "IPAddress": "10.64.12.4" } } } },
        { "Names": ["/p-api-2"], "State": "exited", "Status": "Exited (1)",
          "Labels": { "forge.stack": "prod/orders", "com.docker.compose.service": "api",
                      "com.docker.compose.container-number": "2" } },
        { "Names": ["/other"], "State": "running", "Labels": {} },
    ]);
    let g = group_states(&list);

    assert_eq!(g["prod/orders"].as_array().map(Vec::len), Some(2));
    assert_eq!(g["prod/orders"][0]["health"], "healthy");
    assert_eq!(g["prod/orders"][0]["mesh_ip"], "10.64.12.4");
    assert_eq!(g["prod/orders"][1]["number"], 2);
    assert!(g.get("").is_none());
}

#[test]
fn errors_keep_the_last_lines() {
    let s = (0..30).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
    assert_eq!(last_lines(&s, 2), "28\n29");
}

/// The refusals of the stack folder and host paths, as the control plane
/// sees them (kind and text).
#[test]
fn path_refusals_are_pinned() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().to_str().unwrap().to_owned();

    let rel = walk_host_path("srv/data", false).unwrap_err();
    assert_eq!(seen(rel), ("Invalid", "srv/data: the path must be absolute without `..`".to_owned()));
    let up = walk_host_path("/srv/../etc", false).unwrap_err();
    assert_eq!(seen(up), ("Invalid", "/srv/../etc: the path must be absolute without `..`".to_owned()));

    std::fs::create_dir(format!("{root}/real")).unwrap();
    std::os::unix::fs::symlink(format!("{root}/real"), format!("{root}/link")).unwrap();
    let through = format!("{root}/link/data");
    let e = walk_host_path(&through, false).unwrap_err();
    let expected = format!("{through}: {root}/link is a symbolic link; bind sources must be real folders");
    assert_eq!(seen(e), ("Invalid", expected));

    std::fs::write(format!("{root}/file"), "x").unwrap();
    let below = format!("{root}/file/data");
    let e = walk_host_path(&below, false).unwrap_err();
    assert_eq!(seen(e), ("Invalid", format!("{below}: {root}/file is not a folder")));

    let linked = format!("{root}/link/stack");
    let e = ensure_dir_in("/nowhere", &linked).unwrap_err();
    assert_eq!(seen(e), ("Failed", format!("the stack folder {linked} passes through a symlink")));

    let e = ensure_dir_in("/nowhere", &below).unwrap_err();
    let not_dir = std::io::Error::from_raw_os_error(20);
    assert_eq!(seen(e), ("IoAt", format!("{below}: {not_dir}")));
}

/// The refusals and failures of a Compose command, as the control plane
/// sees them (kind and text).
#[tokio::test]
async fn command_failures_are_pinned() {
    let base = tempfile::tempdir().unwrap();
    let dir = base.path().to_str().unwrap().to_owned();

    let e = compose("p", &dir, &["ps"], SHORT).await.unwrap_err();
    let file = format!("{dir}/{COMPOSE_FILE}");
    let expected = format!("this stack is not deployed on the node ({file} is missing or not a regular file)");
    assert_eq!(seen(e), ("NotFound", expected));

    std::fs::write(&file, "services: {}\n").unwrap();
    std::os::unix::fs::symlink("/etc/hostname", format!("{dir}/{ENV_FILE}")).unwrap();
    let e = compose("p", &dir, &["ps"], SHORT).await.unwrap_err();
    assert_eq!(seen(e), ("Failed", format!("{dir}/{ENV_FILE} is a symbolic link; deploy the stack again")));

    let e = run("sleep", &["5"], std::time::Duration::from_millis(20)).await.unwrap_err();
    assert_eq!(seen(e), ("Failed", "docker 5 timed out".to_owned()));

    let e = run("sh", &["-c", "echo ' pulling' >&2; echo boom >&2; exit 1"], SHORT).await.unwrap_err();
    assert_eq!(seen(e), ("Failed", "docker compose failed: boom".to_owned()));

    let missing = format!("{dir}/no-such-program");
    let e = run(&missing, &[], SHORT).await.unwrap_err();
    let gone = std::io::Error::from_raw_os_error(2);
    assert_eq!(seen(e), ("IoAt", format!("{missing}: {gone}")));
}

/// An operation the catalog refuses is reported as invalid, with the
/// catalog's text.
#[tokio::test]
async fn invalid_operations_are_pinned() {
    let op = forge_catalog::stacks::StackOp::Ps { project: "Bad Name".into(), dir: "relative".into() };
    let why = op.validate().unwrap_err();
    let e = run_op(&op).await.unwrap_err();

    assert_eq!(seen(e), ("Invalid", why));
}

#[test]
fn a_removed_stack_leaves_no_empty_folder() {
    let base = tempfile::tempdir().unwrap();
    let dir = |p: &str| base.path().join(p);

    for d in ["prod/shop", "prod/blog", "dev/shop"] {
        std::fs::create_dir_all(dir(d)).unwrap();
    }

    remove_empty(base.path(), &dir("prod/shop"));
    assert!(!dir("prod/shop").exists() && dir("prod/blog").exists(), "the environment has another stack");
    std::fs::write(dir("prod/blog/notes.txt"), "mine").unwrap();
    remove_empty(base.path(), &dir("prod/blog"));
    assert!(dir("prod/blog/notes.txt").exists(), "data stays");
    remove_empty(base.path(), &dir("dev/shop"));
    assert!(!dir("dev").exists() && base.path().exists());

    let chosen = tempfile::tempdir().unwrap();
    remove_empty(base.path(), chosen.path());
    assert!(chosen.path().exists(), "a chosen folder stays");
}
