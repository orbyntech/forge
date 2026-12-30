use super::*;

/// The ContainerState exception to D-068: unsigned, but only for Forge
/// app containers.
#[test]
fn container_state_is_unsigned_only_for_forge_app_containers() {
    for ok in ["forge-app-uat-web", "forge-app-a-1"] {
        assert!(valid_app_container(ok), "{ok}");
        let req = HelperRequest::parse(&format!(r#"{{"op":"container_state","name":"{ok}"}}"#)).unwrap();
        assert!(req.allowed_unsigned());
    }

    for bad in [
        "postgres",
        "forge-app-",
        "forge-app--x",
        "forge-app-Web",
        "forge-app-a/../b",
        "forge-app-a b",
        &format!("forge-app-{}", "a".repeat(100)),
    ] {
        assert!(!valid_app_container(bad), "{bad}");
        assert!(HelperRequest::parse(&format!(r#"{{"op":"container_state","name":"{bad}"}}"#)).is_err(), "{bad}");
    }

    // Other container operations still need a signed command.
    let inspect = HelperRequest::Container {
        container: ContainerOp::Inspect { id: "forge-app-uat-web".into(), reveal_env: false },
    };
    assert!(!inspect.allowed_unsigned());
}
#[test]
fn container_telemetry_is_a_closed_unsigned_request() {
    let req =
        HelperRequest::parse(r#"{"op":"container_telemetry","telemetry":{"enabled":true,"exclude":["db"],"ack":4}}"#)
            .unwrap();
    assert!(req.allowed_unsigned());
    assert!(HelperRequest::parse(r#"{"op":"container_telemetry","telemetry":{"enabled":true,"cmd":"x"}}"#).is_err());
    let many: Vec<String> = (0..65).map(|i| format!("\"c{i}\"")).collect();
    let line =
        format!(r#"{{"op":"container_telemetry","telemetry":{{"enabled":true,"exclude":[{}]}}}}"#, many.join(","));
    assert!(HelperRequest::parse(&line).is_err(), "bounded");
}

/// The agent asks for sums of one fixed log: it cannot name a file.
#[test]
fn edge_traffic_is_a_closed_unsigned_request() {
    assert!(HelperRequest::parse(r#"{"op":"edge_traffic"}"#).unwrap().allowed_unsigned());
    assert!(HelperRequest::parse(r#"{"op":"edge_traffic","path":"/etc/shadow"}"#).is_err());
}

#[test]
fn a_full_upload_chunk_fits_in_one_request() {
    let data = "A".repeat(forge_core::files::MAX_CHUNK_BYTES.div_ceil(3) * 4);
    let line = format!(
        r#"{{"op":"files","files":{{"op":"upload_chunk","root":{{"kind":"node"}},"path":"/tmp/x","upload":"0123456789abcdef0123456789abcdef","offset":0,"data_b64":"{data}"}}}}"#
    );
    assert!(line.len() > 256 * 1024);
    assert!(HelperRequest::parse(&line).is_ok(), "{:?}", HelperRequest::parse(&line).err());
    let huge = format!(r#"{{"op":"restart_service","name":"{}"}}"#, "a".repeat(MAX_REQUEST_BYTES));
    assert_eq!(HelperRequest::parse(&huge).err().map(|e| e.to_string()).as_deref(), Some("request too large"));
}

#[test]
fn accepts_only_allowlisted_operations() {
    assert!(HelperRequest::parse(r#"{"op":"restart_service","name":"nginx"}"#).is_ok());
    assert!(HelperRequest::parse(r#"{"op":"exec","cmd":"rm -rf /"}"#).is_err());
    assert!(HelperRequest::parse(r#"{"op":"restart_service","name":"x; reboot"}"#).is_err());
    assert!(HelperRequest::parse(r#"{"op":"restart_service","name":"nginx","extra":1}"#).is_err());
    assert!(HelperRequest::parse("not json").is_err());
    assert!(
        HelperRequest::parse(r#"{"op":"package","package":"redis","version":"distro","action":"install"}"#).is_ok()
    );
    assert!(
        HelperRequest::parse(
            r#"{"op":"package","package":"redis","version":"distro","action":"install","params":{"port":"1;id"}}"#
        )
        .is_err()
    );
    assert!(HelperRequest::parse(r#"{"op":"package","package":"evil","version":"1","action":"install"}"#).is_err());
    assert!(HelperRequest::parse(r#"{"op":"container","container":{"kind":"logs","id":"web","tail":100}}"#).is_ok());
    assert!(HelperRequest::parse(r#"{"op":"container","container":{"kind":"stop","id":"../../x"}}"#).is_err());
    assert!(HelperRequest::parse(r#"{"op":"container","container":{"kind":"exec","id":"web"}}"#).is_err());

    // D-114: a container shell is never a plain request line.
    assert!(HelperRequest::parse(r#"{"op":"container_exec","exec":{"container":"web","cols":80,"rows":24}}"#).is_err());
    let shell = HelperRequest::from_command(&forge_proto::Command::ContainerExecOpen(
        forge_proto::messages::ContainerExecOpen {
            container: "web".into(),
            cols: 80,
            rows: 24,
            idle_secs: 60,
            lifetime_secs: 60,
            ..Default::default()
        },
    ));
    assert!(matches!(&shell, Ok(Some(HelperRequest::ContainerExec { exec })) if exec.container == "web"));
    assert!(shell.is_ok_and(|r| r.is_some_and(|r| !r.allowed_unsigned())));
    assert!(
        HelperRequest::from_command(&forge_proto::Command::ContainerExecOpen(
            forge_proto::messages::ContainerExecOpen { container: "web;id".into(), ..Default::default() }
        ))
        .is_err()
    );
    assert!(
        HelperRequest::parse(r#"{"op":"container","container":{"kind":"pull","image":"nginx:1.27 --x"}}"#).is_err()
    );
    assert!(ContainerOp::from_wire("pull", "", "ghcr.io/org/app:1.2", 0, "", false).is_ok());
    assert!(ContainerOp::from_wire("logs", "web", "", 100, "1731234567.123456789", false).is_ok());
    assert!(ContainerOp::from_wire("logs", "web", "", 100, "1731234567&until=1", false).is_err());
    assert_eq!(
        ContainerOp::from_wire("inspect", "web", "", 0, "", true).ok(),
        Some(ContainerOp::Inspect { id: "web".into(), reveal_env: true })
    );

    // Other operations never carry values, whatever the flag says.
    assert_eq!(
        ContainerOp::from_wire("stats", "web", "", 0, "", true).ok(),
        Some(ContainerOp::Stats { id: "web".into() })
    );

    let runtime = |ids: Vec<String>| {
        ContainerOp::from_action(&forge_proto::messages::ContainerAction {
            op: "runtime".into(),
            ids,
            ..Default::default()
        })
    };
    let ids = vec!["web".to_owned(), "db".to_owned()];
    assert_eq!(runtime(ids.clone()).ok(), Some(ContainerOp::Runtime { ids }));
    assert!(runtime(Vec::new()).is_err());
    assert!(runtime(vec!["a b".into()]).is_err());
    let many: Vec<String> = (0..=forge_proto::messages::MAX_RUNTIME_IDS).map(|i| format!("c{i}")).collect();
    assert!(runtime(many).is_err());
}
