//! What to say when a command's exit status never came. A lost connection
//! says nothing about the command: it may have worked.

use serde_json::Value;

use crate::error::{CliError, Exit};

/// The connection went away before the server said how it ended.
pub(super) const LOST: &str = "connection_lost";
const UNKNOWN: &str = "result_unknown";

/// The error for a command without an exit status. `session` finds it in
/// the history.
pub(super) fn unfinished(reason: &str, session: Option<&str>) -> CliError {
    let look = session.map_or_else(String::new, |s| format!(" See `forge nodes exec-history --mine --session {s}`."));

    let (text, code) = match reason {
        "revoked" => ("the session was revoked while the command ran; its result is not known".to_owned(), reason),
        "window_closed" => ("your access window closed before the command ended".to_owned(), reason),
        "session_ended" => ("your access ended while the command ran; its result is not known".to_owned(), reason),
        "max_lifetime" => {
            ("the command ran longer than a session may last; its result is not known".to_owned(), reason)
        }
        LOST | "closed" | "client_gone" | "client_closed" => {
            ("the connection was lost while the command ran; its result is not known".to_owned(), UNKNOWN)
        }
        other => (format!("the command did not finish ({other})"), other),
    };

    CliError::new(Exit::General, format!("{text}.{look}")).with_code(code)
}

/// Shows a `notice` frame. In a raw terminal a line also needs a return.
pub(super) fn notice(v: &Value, raw: bool) {
    let Some(message) = v["message"].as_str() else { return };

    if raw {
        crate::errln!("\r\nforge: {message}\r");
    } else {
        crate::errln!("forge: {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_connection_is_not_a_failure() {
        let e = unfinished(LOST, Some("abc"));
        assert!(e.to_string().contains("not known") && e.to_string().contains("--session abc"), "{e}");
        assert!(!e.to_string().contains("failed"));
        assert!(unfinished("odd", None).to_string().contains("(odd)"));
    }
}
