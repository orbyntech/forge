//! `forge auth step-up --browser`: the browser verifies the person (with a
//! passkey or a code) and signs this context in again, as the same person,
//! with a session that carries MFA. The old session ends.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::{Target, creds, login};

/// What the command prints; the same shape as a step-up with a code.
#[derive(Serialize)]
struct SteppedUp {
    mfa: bool,
}

/// The user's id in an answer of `GET /me`.
fn user_id(me: &Value) -> Option<&str> {
    me["user"]["id"].as_str().filter(|id| !id.is_empty())
}

/// Why the new sign-in must not replace the old one, if so.
fn refuse(before: &Value, after: &Value) -> Option<CliError> {
    if user_id(after).is_none() || user_id(before) != user_id(after) {
        return Some(
            CliError::new(Exit::Conflict, "the browser is signed in as someone else; sign in there as yourself, or run `forge auth login` to switch")
                .with_code("other_user"),
        );
    }

    (after["mfa"] != true).then(|| {
        CliError::new(
            Exit::MfaRequired,
            "the browser session verified no second factor; an older server cannot ask for it: use `forge auth step-up` with a code",
        )
        .with_code("step_up_required")
    })
}

pub(crate) async fn step_up(t: &Target, mut old: Api, timeout: Duration) -> Result<Value> {
    let name = t.context.clone().ok_or_else(|| CliError::usage("step-up needs a context: `forge auth login` first"))?;
    let before = old.get("/api/v1/me").await?;
    let tokens = login::browser(&t.server, t.ca_file.as_deref(), timeout, login::Ask::Mfa).await?;
    let mut new = Api::with_context(t.server.clone(), t.ca_file.as_deref(), name.clone(), tokens.clone())?;
    let after = new.get("/api/v1/me").await?;

    if let Some(e) = refuse(&before, &after) {
        // Best effort: the session that is not kept would expire by itself.
        let _ = new.logout().await;
        return Err(e);
    }

    creds::save(&name, &tokens)?;

    if old.logout().await.is_err() {
        crate::errln!("warning: the earlier session could not be ended; see `forge auth sessions list`");
    }

    Ok(serde_json::to_value(SteppedUp { mfa: true })?)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_the_same_person_with_a_verified_factor_is_accepted() {
        let me = |id: &str, mfa: bool| json!({ "user": { "id": id }, "mfa": mfa });
        let code = |e: Option<CliError>| e.map(|e| e.code);
        assert!(refuse(&me("a", false), &me("a", true)).is_none());
        assert_eq!(code(refuse(&me("a", false), &me("b", true))).as_deref(), Some("other_user"));
        assert_eq!(code(refuse(&json!({}), &json!({ "mfa": true }))).as_deref(), Some("other_user"), "no ids");
        assert_eq!(code(refuse(&me("a", false), &me("a", false))).as_deref(), Some("step_up_required"));
    }
}
