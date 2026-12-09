//! New-token bodies and their restrictions from `--allow` flags.

use forge_api_types::api_key::{NewKey, NewTokenGrant};
use serde_json::Value;

use super::lookup::cluster_id;
use crate::api::Api;
use crate::error::Result;

/// A token's `restrictions` from `--allow <kind>:<id>=<action>[,…]` flags
/// (personal and service-account tokens alike); `None` without any.
pub(crate) async fn restrictions(api: &mut Api, allow: &[String]) -> Result<Option<Vec<NewTokenGrant>>> {
    if allow.is_empty() {
        return Ok(None);
    }

    let mut grants = Vec::new();

    for a in allow {
        let Some((scope, actions)) = a.split_once('=') else {
            return Err(crate::error::CliError::new(
                crate::error::Exit::Usage,
                format!("--allow `{a}`: expected <kind>:<id>=<action>[,<action>…]"),
            ));
        };

        let scope = match scope.split_once(':') {
            Some(("cluster", c)) => format!("cluster:{}", cluster_id(api, c).await?),
            _ => scope.to_owned(),
        };

        grants.push(grant(scope, actions));
    }

    Ok(Some(grants))
}

/// One entry of a token's `restrictions`: `actions` is the comma-separated
/// list after the `=` of an `--allow` flag.
pub(crate) fn grant(scope: String, actions: &str) -> NewTokenGrant {
    let actions = actions.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned).collect();

    NewTokenGrant { scope, actions }
}

/// The yes/no flags of a new token.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TokenFlags {
    /// A token that never expires.
    pub never_expires: bool,
    /// May run MFA-guarded actions without a prompt.
    pub elevated: bool,
}

/// The body of `POST /api/v1/api-keys` and `/service-accounts/{id}/tokens`.
/// `elevated` and `restrictions` are sent only when set.
pub(crate) fn token_body(
    name: String,
    expires_days: Option<u32>,
    flags: TokenFlags,
    restrictions: Option<Vec<NewTokenGrant>>,
) -> Result<Value> {
    let TokenFlags { never_expires, elevated } = flags;

    Ok(serde_json::to_value(NewKey { name, expires_days, never_expires, elevated, restrictions })?)
}

#[cfg(test)]
mod tests;
