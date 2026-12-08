use std::collections::BTreeMap;

use super::*;

#[test]
fn creates_take_no_driver_options() {
    let v = serde_json::json!({"op": "volume_create", "name": "data", "driver_opts": {"device": "/"}});
    assert!(serde_json::from_value::<DockerOp>(v).is_err(), "unknown fields are refused");
    let v = serde_json::json!({"op": "network_create", "name": "app", "driver": "macvlan"});
    assert!(serde_json::from_value::<DockerOp>(v).is_err(), "only bridge and overlay");
}

#[test]
fn protected_networks_stay() {
    for n in ["bridge", "host", "ingress", "forge-net-0190"] {
        assert!(DockerOp::NetworkRemove { id: n.into() }.validate().is_err(), "{n}");
    }

    assert!(DockerOp::NetworkRemove { id: "app_default".into() }.validate().is_ok());
    let create = |name: &str, subnet: Option<&str>, attachable: bool, driver: NetworkDriver| DockerOp::NetworkCreate {
        name: name.into(),
        driver,
        subnet: subnet.map(str::to_owned),
        gateway: None,
        internal: false,
        attachable,
        labels: BTreeMap::new(),
    };
    assert!(create("app", Some("10.30.0.0/24"), false, NetworkDriver::Bridge).validate().is_ok());
    assert!(create("forge-x", None, false, NetworkDriver::Bridge).validate().is_err());
    assert!(create("app", Some("10.30.0.0"), false, NetworkDriver::Bridge).validate().is_err());
    assert!(create("app", Some("10.0.0.0/8"), false, NetworkDriver::Bridge).validate().is_err(), "too wide");
    assert!(create("app", Some("127.0.0.0/16"), false, NetworkDriver::Bridge).validate().is_err());
    assert!(create("app", Some("169.254.0.0/16"), false, NetworkDriver::Bridge).validate().is_err());
    let mut gw = create("app", Some("10.30.0.0/24"), false, NetworkDriver::Bridge);
    if let DockerOp::NetworkCreate { gateway, .. } = &mut gw {
        *gateway = Some("10.31.0.1".into());
    }
    assert!(gw.validate().is_err(), "the gateway lies in the subnet");
    assert!(create("app", None, true, NetworkDriver::Bridge).validate().is_err(), "attachable is overlay only");
}

#[test]
fn names_and_images_are_checked() {
    assert!(DockerOp::ImageRemove { id: "sha256:".to_owned() + &"a".repeat(64), force: false }.validate().is_ok());
    assert!(DockerOp::ImageRemove { id: "nginx:1.27".into(), force: false }.validate().is_ok());
    assert!(DockerOp::ImageRemove { id: "../../x".into(), force: false }.validate().is_err());
    assert!(DockerOp::VolumeRemove { name: "-rf".into(), force: false }.validate().is_err());
    let mut labels = BTreeMap::new();
    labels.insert("forge.managed".to_owned(), "true".to_owned());
    assert!(
        DockerOp::VolumeCreate { name: "data".into(), labels, remote: None }.validate().is_err(),
        "forge.* is reserved"
    );
    assert!(DockerOp::ImagePull { image: "nginx".into(), registry_auth: Some("a b".into()) }.validate().is_err());
}

#[test]
fn credentials_never_print() {
    let op = DockerOp::ImagePull { image: "ghcr.io/a/b:1".into(), registry_auth: Some("c2VjcmV0".into()) };
    assert!(!format!("{op:?}").contains("c2VjcmV0"));
    assert!(!op.read_only());
    assert!(DockerOp::Images {}.read_only());
    assert_eq!(op.kind(), "image");
}
