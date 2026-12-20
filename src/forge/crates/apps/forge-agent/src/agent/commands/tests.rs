use forge_proto::messages::RefusalCode;

use super::coded_result;
use crate::executor::CommandError;

#[test]
fn refusal_codes_reach_the_result() {
    let refused = CommandError::refused(RefusalCode::Unsupported, "docker too old");
    let r = coded_result(Err(refused), "op-1".into());

    assert!(!r.ok);
    assert_eq!(r.error, "docker too old");
    assert_eq!(r.error_code, RefusalCode::Unsupported.as_str());

    let plain = coded_result(Err(CommandError::from("boom".to_owned())), "op-2".into());

    assert_eq!(plain.error, "boom");
    assert!(plain.error_code.is_empty());

    let ok = coded_result(Ok(serde_json::json!({ "x": 1 })), "op-3".into());

    assert!(ok.ok);
    assert_eq!(ok.output, r#"{"x":1}"#);
}
