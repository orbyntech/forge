//! The SSH accounts saved for a node's terminal (D-078): the list's bounds
//! and how an account is added to it.

use forge_core::tags::{NodeLoginRepository, valid_login};
use forge_core::{DomainResult, ServerId, Timestamp};

/// Most saved accounts per node.
pub const MAX_LOGINS: usize = 32;

/// Adds `login` to the end of a node's saved list. Returns the list before
/// the change, or `None` when nothing changed (already saved, invalid, or
/// the list is full).
pub async fn save_login(
    repo: &dyn NodeLoginRepository,
    server: ServerId,
    login: &str,
    now: Timestamp,
) -> DomainResult<Option<Vec<String>>> {
    if !valid_login(login) {
        return Ok(None);
    }

    let before = repo.logins_of(server).await?;
    if before.iter().any(|l| l == login) || before.len() >= MAX_LOGINS {
        return Ok(None);
    }

    let mut after = before.clone();
    after.push(login.to_owned());
    repo.set_logins(server, &after, now).await?;

    Ok(Some(before))
}
