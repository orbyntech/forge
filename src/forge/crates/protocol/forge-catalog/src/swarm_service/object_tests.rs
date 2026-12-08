use serde_json::json;

use super::*;
use crate::swarm_stack::ObjectKind;

#[test]
fn file_refs_are_checked_and_mounted_by_name() {
    let ok =
        FileRef { name: "db_password".into(), target: String::new(), uid: "0".into(), gid: "0".into(), mode: 0o400 };
    assert!(ok.validate(ObjectKind::Secret).is_ok());
    assert_eq!(ok.file(ObjectKind::Secret), "db_password");
    assert_eq!(ok.file(ObjectKind::Config), "/db_password");
    let bad = FileRef { target: "../etc/passwd".into(), ..ok.clone() };
    assert!(bad.validate(ObjectKind::Secret).is_err());
    let bad = FileRef { uid: "root".into(), ..ok };
    assert!(bad.validate(ObjectKind::Secret).is_err());
    let s: SwarmSettings = serde_json::from_value(json!({"secrets": [{"name": "db"}]})).unwrap();
    assert_eq!((s.secrets[0].mode, s.secret_env), (0o444, SecretEnv::Env));
}
