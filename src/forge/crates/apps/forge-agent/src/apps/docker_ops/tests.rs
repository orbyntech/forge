use serde_json::{Value, json};

use super::*;

#[test]
fn image_users_count_stopped_containers() {
    let containers = json!([
        { "Names": ["/web"], "ImageID": "sha256:aaa", "State": "exited" },
        { "Names": ["/api"], "ImageID": "sha256:aaa", "State": "running" },
    ]);
    let used = image_users(&containers);
    assert_eq!(used.get("sha256:aaa").map(Vec::len), Some(2));
    assert!(!used.contains_key("sha256:bbb"), "an image no container uses has no users");
}

#[test]
fn the_bridge_names_its_interface() {
    let v = json!({ "IPAM": { "Config": [{ "Gateway": "172.17.0.1" }] }, "Options": { "com.docker.network.bridge.name": "br-forge" } });
    let b = bridge_of(&v).unwrap();
    assert_eq!((b.iface.as_str(), b.gateway.to_string().as_str()), ("br-forge", "172.17.0.1"));
    let plain = json!({ "IPAM": { "Config": [{ "Gateway": "172.17.0.1" }] } });
    assert_eq!(bridge_of(&plain).unwrap().iface, "docker0");
    assert!(
        bridge_of(&json!({ "IPAM": { "Config": [{ "Gateway": "203.0.113.1" }] } })).is_none(),
        "never a public gateway"
    );
}

#[test]
fn queries_are_encoded() {
    assert_eq!(enc("ghcr.io/a/b"), "ghcr.io%2Fa%2Fb");
    assert_eq!(enc("{\"x\":1}"), "%7B%22x%22%3A1%7D");
}

#[test]
fn tags_split_after_the_registry_host() {
    assert_eq!(split_tag("nginx:1.27"), ("nginx", "1.27"));
    assert_eq!(split_tag("registry:5000/team/app"), ("registry:5000/team/app", "latest"));
    assert_eq!(split_tag("registry:5000/team/app:v2"), ("registry:5000/team/app", "v2"));
}

#[test]
fn views_are_compact_and_flag_protected_networks() {
    let img = image_view(&json!({"Id": "sha256:abcdef0123456789", "RepoTags": ["<none>:<none>"], "Size": 10}));
    assert_eq!(img["id"], "abcdef012345");
    assert_eq!(img["dangling"], true);
    let net = network_view(&json!({"Id": "n1", "Name": "forge-net-x", "Containers": {"a": {}}}));
    assert_eq!(net["protected"], true);
    assert_eq!(net["containers"], 1);
    let df = disk_usage(&json!({"Images": [{"Size": 5}, {"Size": 7}], "Volumes": [{"UsageData": {"Size": -1}}]}));
    assert_eq!(df["images"]["bytes"], 12);
    assert_eq!(df["volumes"]["bytes"], 0);
}

#[test]
fn events_are_newest_first_and_capped() {
    let text = (0..1200)
        .map(|i| format!("{{\"time\":{i},\"Type\":\"container\",\"Action\":\"start\"}}"))
        .collect::<Vec<_>>()
        .join("\n");
    let ev = event_lines(&text);
    assert_eq!(ev.len(), MAX_EVENTS);
    assert_eq!(ev[0]["time"], 1199);
}

#[test]
fn an_event_says_the_signal_and_the_exit_code() {
    let event = |action: &str, key: &str, value: &str| {
        let mut e = raw_event(1, action);
        e["Actor"]["Attributes"][key] = value.into();
        event_view(&e)
    };

    assert_eq!(event("kill", "signal", "15")["signal"], 15);
    assert_eq!(event("die", "exitCode", "137")["exit_code"], 137);
    assert!(event_view(&raw_event(1, "start"))["signal"].is_null());
}

#[test]
fn routes_are_read_and_overlaps_found() {
    let text = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
eth0\t00000000\t0102000A\t0003\t0\t0\t0\t00000000\n\
eth0\t0002000A\t00000000\t0001\t0\t0\t0\t00FFFFFF\n";
    let routes = ipv4_routes(text);
    assert_eq!(routes.len(), 1, "the default route is left out");
    assert_eq!(routes[0], ("10.0.2.0".parse().unwrap(), 24));
    let net = forge_catalog::docker_ops::subnet("10.0.0.0/16").unwrap();
    assert!(overlaps(routes[0], net));
    let other = forge_catalog::docker_ops::subnet("10.30.0.0/24").unwrap();
    assert!(!overlaps(routes[0], other));
}

#[test]
fn forge_containers_are_recognised() {
    assert!(forge_container(&json!({"Labels": {"forge.app": "prod/web"}})));
    assert!(forge_container(&json!({"Config": {"Labels": {"forge.spec": "x"}}})));
    assert!(!forge_container(&json!({"Labels": {"com.example": "x"}})));
}

#[test]
fn image_details_keep_env_for_the_control_plane_to_filter() {
    let d = image_detail(
        &json!({"Id": "sha256:0123456789abcdef", "Config": {"Env": ["TOKEN=s3cret", "PATH=/bin"]}, "RootFS": {"Layers": ["a", "b"]}}),
    );
    assert_eq!(d["env"][0]["key"], "TOKEN");
    assert_eq!(d["layers"], 2);
}

#[test]
fn ipv6_routes_are_read() {
    let text = "fd000000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n\
00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 eth0\n";
    let r = ipv6_routes(text);
    assert_eq!(r, vec![("fd00::".parse().unwrap(), 64)]);
}

/// A subnet that does not parse is refused as invalid input.
#[tokio::test]
async fn a_bad_subnet_is_pinned() {
    let e = subnet_free("not-a-subnet").await.unwrap_err();
    assert_eq!(crate::error::seen(e), ("Invalid", "invalid subnet".to_owned()));
}

fn raw_event(second: i64, action: &str) -> Value {
    json!({
        "time": second, "timeNano": second * 1_000_000_000, "Type": "container", "Action": action,
        "Actor": { "ID": "0123456789abcdef", "Attributes": { "name": "shop" } }
    })
}

/// Health checks no longer push a container's start out of the list.
#[test]
fn exec_events_are_not_kept() {
    let log = EventLog::default();
    log.push(&raw_event(1, "start"));

    for i in 0..2000 {
        log.push(&raw_event(2 + i, "exec_start: /bin/sh -c true"));
    }

    log.push(&raw_event(3000, "health_status: healthy"));
    assert!(log.since(0).is_none(), "Docker is asked while it is not followed");

    let text = [raw_event(1, "die"), raw_event(2, "exec_die")].map(|e| e.to_string()).join("\n");
    assert_eq!(event_lines(&text).len(), 1);
}

/// What the stream delivers is kept once, also when Docker repeats the last
/// second after a reconnect.
#[tokio::test]
async fn followed_events_are_kept_once_and_newest_first() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("docker.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    let body = [raw_event(10, "create"), raw_event(20, "exec_die"), raw_event(20, "start")].map(|e| format!("{e}\n"));

    let server = tokio::spawn(async move {
        let mut asked = Vec::new();

        for _ in 0..2 {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).await.unwrap();
            asked.push(String::from_utf8_lossy(&buf[..n]).lines().next().unwrap().to_owned());
            let text = body.concat();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
            s.write_all(format!("{head}{text}").as_bytes()).await.unwrap();
        }

        asked
    });

    let log = EventLog::default();
    log.follow(&socket).await.unwrap();
    log.follow(&socket).await.unwrap();
    assert!(server.await.unwrap()[1].contains("/events?since=20 "), "goes on from the last event");

    let actions = |since| -> Vec<String> {
        log.since(since).unwrap().iter().map(|e| e["action"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(actions(0), ["start", "create"]);
    assert_eq!(actions(15), ["start"]);
}
