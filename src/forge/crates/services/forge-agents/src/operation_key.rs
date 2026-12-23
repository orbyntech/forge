//! The agent's own id for one change (D-296).
//!
//! Every change tool takes an optional `operation_key`. Asking again with
//! the same key on the same connection returns the first change in its
//! current state instead of running or queuing a second one. The key is
//! Forge's: it is taken out of the arguments before the REST request is
//! built.

use forge_core::{DomainError, DomainResult};
use serde_json::Value;

/// The argument name.
pub const ARGUMENT: &str = "operation_key";
/// Longest key accepted.
pub const MAX_LEN: usize = 128;
/// The JSON Schema pattern advertised for the argument.
pub const PATTERN: &str = "^[A-Za-z0-9._:-]{1,128}$";
/// The description advertised for the argument.
pub const DESCRIPTION: &str = "Your own id for this change (1-128 letters, digits, '.', '_', ':' or '-'). Asking \
                               again with the same key returns the first request instead of making a second one.";

/// Whether `key` is a valid operation key.
#[must_use]
pub fn valid(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_LEN && key.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

/// Takes the key out of a change's arguments. `Ok(None)` when there is none;
/// an error for a key that is not a short plain string.
pub fn take(args: &mut Value) -> DomainResult<Option<String>> {
    let Some(v) = args.as_object_mut().and_then(|m| m.remove(ARGUMENT)) else {
        return Ok(None);
    };

    match v.as_str() {
        Some(k) if valid(k) => Ok(Some(k.to_owned())),
        _ => {
            Err(DomainError::Invalid(format!("`{ARGUMENT}` must be 1-{MAX_LEN} letters, digits, '.', '_', ':' or '-'")))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn keys_are_taken_out_and_checked() {
        let mut args = json!({ "stack": "st_1", "operation_key": "retry-1" });
        assert_eq!(take(&mut args).unwrap().as_deref(), Some("retry-1"));
        assert_eq!(args, json!({ "stack": "st_1" }));

        let mut none = json!({ "stack": "st_1" });
        assert_eq!(take(&mut none).unwrap(), None);

        for bad in [json!(""), json!("a b"), json!(7), json!("x".repeat(MAX_LEN + 1))] {
            let mut args = json!({ "operation_key": bad });
            assert!(take(&mut args).is_err(), "{args}");
        }
    }
}
