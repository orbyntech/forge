use super::{api_answer, demux, docker_error, env_values, inspect_view};

/// A health check's exec: the argv untouched, the container's own user,
/// no TTY, no stdin, nothing privileged.
#[test]
fn exec_bodies_carry_the_argv_and_nothing_that_widens_it() {
    let cmd = vec!["sh".to_owned(), "-c".to_owned(), "echo \"$(id)\"; exit 3".to_owned()];
    let v = super::exec_create_body(&cmd);
    assert_eq!(v["Cmd"], serde_json::json!(["sh", "-c", "echo \"$(id)\"; exit 3"]));
    assert_eq!((v["Tty"].as_bool(), v["AttachStdin"].as_bool()), (Some(false), Some(false)));

    for absent in ["User", "Privileged", "Env", "WorkingDir"] {
        assert!(v.get(absent).is_none(), "{absent}");
    }
}

#[test]
fn only_processes_of_the_container_are_ended() {
    let id = "a".repeat(64);
    let v2 = format!("0::/system.slice/docker-{id}.scope\n");
    let v1 = format!("12:pids:/docker/{id}\n11:cpu:/docker/{id}\n");
    assert!(super::in_container_cgroup(&v2, &id) && super::in_container_cgroup(&v1, &id));
    assert!(!super::in_container_cgroup("0::/user.slice/user-1000.slice\n", &id));
    assert!(!super::in_container_cgroup(&v2, &"b".repeat(64)));

    // A short or empty id would match too much: refused.
    assert!(!super::in_container_cgroup(&v2, "aaaa") && !super::in_container_cgroup(&v2, ""));
}

#[tokio::test]
async fn exec_is_limited_to_forge_app_containers() {
    let stuck = std::sync::Arc::new(super::StuckRuns::default());

    for name in ["postgres", "forge-app-", "forge-app-a/../b"] {
        let target = super::ExecTarget { container: name.into(), app_label: "a/b".into(), check: "k".into() };
        let r = super::exec_in_app(&target, &["true".to_owned()], std::time::Duration::from_secs(1), &stuck).await;
        assert!(r.is_err_and(|e| e.to_string().contains("not a Forge app container")), "{name}");
    }
}

/// `forge-app-a-b-c` is the name of `a-b`/`c` and of `a`/`b-c`: only
/// the label Forge set says whose container it is.
#[test]
fn the_label_decides_whose_container_it_is() {
    let c = serde_json::json!({ "Name": "/forge-app-a-b-c", "Config": { "Labels": { "forge.app": "a-b/c" } } });
    assert!(super::is_app_container(&c, "a-b/c"));
    assert!(!super::is_app_container(&c, "a/b-c"));
    let unlabelled = serde_json::json!({ "Name": "/forge-app-a-b-c", "Config": { "Labels": {} } });
    assert!(!super::is_app_container(&unlabelled, "a-b/c"), "a container someone else named like ours");
    assert!(!super::is_app_container(&serde_json::json!({}), "a-b/c"));
}

/// The end of a run's output is kept, whatever came before and however
/// the stream is cut into reads.
#[test]
fn the_end_of_the_exec_stream_is_kept() {
    let frame = |kind: u8, payload: &[u8]| {
        let mut f = vec![kind, 0, 0, 0];
        f.extend_from_slice(&u32::try_from(payload.len()).unwrap_or(0).to_be_bytes());
        f.extend_from_slice(payload);
        f
    };
    let mut raw = frame(1, &vec![b'a'; 200_000]);
    raw.extend(frame(2, b"warning\n"));
    raw.extend(frame(1, b""));
    raw.extend(frame(1, b"THE-END\n"));

    for chunk in [1usize, 7, 4096, raw.len()] {
        let mut t = super::StreamTail::default();

        for part in raw.chunks(chunk) {
            t.feed(part);
        }

        assert_eq!(t.tail.len(), super::EXEC_TAIL, "chunks of {chunk}");
        assert!(t.tail.ends_with(b"warning\nTHE-END\n"), "chunks of {chunk}");
        assert!(!t.tail.contains(&0), "no frame header in the output");
    }
}

/// Dropping a started run (timeout, or the agent went away) marks it
/// stuck at once, so the check is not started again before it is gone.
#[tokio::test]
async fn a_dropped_exec_is_remembered_until_it_is_ended() {
    let stuck = std::sync::Arc::new(super::StuckRuns::default());
    let guard = |armed| super::ExecGuard {
        exec: "abc".into(),
        container: "c".repeat(64),
        check: "uat/api/liveness/cmd".into(),
        stuck: stuck.clone(),
        armed,
    };
    guard(true).disarm();
    assert!(stuck.get("uat/api/liveness/cmd").is_none(), "a finished run leaves nothing");
    drop(guard(true));
    assert_eq!(stuck.get("uat/api/liveness/cmd"), Some(("abc".to_owned(), "c".repeat(64))));
}

/// `inspect` returns environment names by default and values only on request.
#[test]
fn inspect_reveals_values_only_when_asked() {
    let v = serde_json::json!({
        "Id": "0123456789abcdef0123", "Name": "/web",
        "Config": { "Env": ["DB_PASSWORD=s3cret", "FLAG", "A=b=c"], "Image": "nginx" },
        "State": { "Running": true }
    });
    let plain = inspect_view(&v);
    assert_eq!(plain["env_keys"], serde_json::json!(["DB_PASSWORD", "FLAG", "A"]));
    assert!(plain.get("env").is_none() && !plain.to_string().contains("s3cret"));
    assert_eq!(
        env_values(&v),
        serde_json::json!([
            { "key": "DB_PASSWORD", "value": "s3cret" },
            { "key": "FLAG", "value": "" },
            { "key": "A", "value": "b=c" }
        ])
    );
}

/// Mounts say what they are and networks carry the address; the command,
/// which can hold a password, stays on the node.
#[test]
fn inspect_describes_mounts_and_networks_but_not_the_command() {
    let v = serde_json::json!({
        "Id": "0123456789abcdef0123", "Name": "/web",
        "Config": { "Image": "redis", "Cmd": ["redis-server", "--requirepass", "s3cret"] },
        "Mounts": [
            { "Type": "volume", "Name": "data", "Source": "/var/lib/docker/volumes/data/_data", "Destination": "/data", "Mode": "z", "RW": true },
            { "Type": "bind", "Source": "/srv/conf", "Destination": "/conf", "Mode": "", "RW": false }
        ],
        "NetworkSettings": { "Networks": { "app": { "IPAddress": "192.0.2.10" }, "idle": { "IPAddress": "" } } }
    });
    let out = inspect_view(&v);

    assert_eq!(out["mounts"][0]["type"], "volume");
    assert_eq!(out["mounts"][0]["name"], "data");
    assert_eq!((&out["mounts"][1]["type"], &out["mounts"][1]["rw"]), (&"bind".into(), &false.into()));
    assert_eq!(out["networks"].as_array().map(Vec::len), Some(2));
    assert_eq!(out["network_ips"], serde_json::json!([{ "name": "app", "ip": "192.0.2.10" }]));
    assert!(!out.to_string().contains("s3cret"));
}

/// Only four fields leave the helper for an unsigned ContainerState.
#[test]
fn container_state_returns_four_fields_only() {
    let inspect = serde_json::json!({
        "Id": "0123456789abcdef0123",
        "Name": "/forge-app-uat-web",
        "Config": { "Env": ["DB_PASSWORD=s3cret"], "Labels": { "forge.app": "web" } },
        "State": { "Running": true, "Status": "running", "Health": { "Status": "healthy", "Log": [{"Output": "secret"}] } },
        "Mounts": [{ "Source": "/srv" }]
    });
    let v = super::state_view(&inspect);
    assert_eq!(v, serde_json::json!({"id": "0123456789ab", "running": true, "status": "running", "health": "healthy"}));
    assert!(!v.to_string().contains("s3cret") && !v.to_string().contains("secret"));
}
#[test]
fn demultiplexes_log_frames() {
    let mut raw = vec![1, 0, 0, 0, 0, 0, 0, 6];
    raw.extend_from_slice(b"hello\n");
    raw.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 4]);
    raw.extend_from_slice(b"err\n");
    assert_eq!(demux(&raw), "hello\nerr\n");
    assert_eq!(demux(b"plain tty output"), "plain tty output");
}

/// Docker's refusals reach the control plane as this text.
#[test]
fn docker_error_messages_are_pinned() {
    let e = docker_error(404, br#"{"message":"No such container: web"}"#);
    assert_eq!(e.to_string(), "Docker: No such container: web (HTTP 404)");
    assert_eq!(docker_error(500, b" plain text \n").to_string(), "Docker: plain text (HTTP 500)");

    let mid = b"{\"status\":\"Pulling\"}\n{\"error\":\"pull access denied\"}\n";
    assert_eq!(api_answer(200, mid).unwrap_err().to_string(), "Docker: pull access denied");
    assert_eq!(
        api_answer(409, br#"{"message":"name in use"}"#).unwrap_err().to_string(),
        "Docker: name in use (HTTP 409)"
    );
    assert_eq!(api_answer(404, b"").unwrap(), None);
}

#[test]
fn the_health_word_comes_from_the_status_line() {
    let of = |status| super::health_in(Some(status));

    assert_eq!(of("Up 2 minutes (healthy)"), "healthy");
    assert_eq!(of("Up 2 minutes (unhealthy)"), "unhealthy");
    assert_eq!(of("Up 2 seconds (health: starting)"), "starting");
    assert_eq!((of("Up 2 minutes"), super::health_in(None)), ("", ""));
}
