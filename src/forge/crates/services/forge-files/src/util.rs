//! Small encoding and id helpers.

use serde_json::Value;

use crate::{FileError, FileResult};

pub(crate) fn b64(data: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(data)
}
/// A fresh id for an approved root (`fr_` and 24 hex digits).
#[must_use]
pub fn new_root_id() -> String {
    format!("fr_{}", random_hex(12))
}

pub(crate) fn random_hex(bytes: usize) -> String {
    use ring::rand::SecureRandom as _;
    let mut b = vec![0u8; bytes];
    let _ = ring::rand::SystemRandom::new().fill(&mut b);

    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The bytes of a node read answer.
pub(crate) fn decode_b64(v: &Value) -> FileResult<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(v["content_b64"].as_str().unwrap_or_default())
        .map_err(|_| FileError::Internal("the node sent invalid content".into()))
}
