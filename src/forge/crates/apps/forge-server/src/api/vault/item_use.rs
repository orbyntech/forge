//! Vault items used by other areas: the checks before a feature attaches
//! an item, and opening one after the check.

use forge_core::ports::{RoleBindingRepository, VaultRepository};
use forge_core::{Action, DomainError, EntityKind, EntityRef, VaultItemId, WorkspaceId};

use super::{aad, bad, load_item, require_admin_role};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// The password of item `id`, for another feature that already checked
/// [`VaultUse::authorize_item_use`] or [`authorize_item_attach`] (e.g. a Swarm secret
/// made from it, D-171).
async fn open_item_in(
    vault: &dyn VaultRepository,
    envelope: &forge_secrets::Envelope,
    ws: WorkspaceId,
    id: VaultItemId,
) -> ApiResult<Vec<u8>> {
    let item = load_item(vault, ws, id).await?;
    Ok(envelope.open(&item.sealed, &aad(id)).map_err(DomainError::internal)?)
}

/// The ports the vault item checks of other areas read, so those areas
/// hold no store.
#[derive(Debug, Clone)]
pub struct VaultUse {
    /// Whose role makes them a platform administrator.
    pub bindings: std::sync::Arc<dyn RoleBindingRepository>,
    /// The items, to check that one exists in the workspace.
    pub vault: std::sync::Arc<dyn VaultRepository>,
}

impl VaultUse {
    /// Checks that `caller` may use vault item `id` of workspace `ws` from
    /// another feature (e.g. a health-check header, D-085): the same rules as
    /// revealing it (platform administrators, no API keys, `secret.read` with
    /// its MFA guardrail), and the item must exist. Denials are audited as
    /// `what`.
    pub async fn authorize_item_use(
        &self,
        caller: &Caller,
        ws: WorkspaceId,
        id: VaultItemId,
        what: &str,
    ) -> ApiResult<()> {
        require_admin_role(self.bindings.as_ref(), caller, ws, what).await?;
        let target = EntityRef::new(EntityKind::Workspace, ws);

        if caller.via_api_key() {
            caller.audit_denied(what, &target, Some(ws), "vault items cannot be used with an API key").await;
            return Err(ApiError::forbidden("vault items cannot be used with an API key"));
        }

        caller.authorize(Action::SecretRead, target).await?;
        load_item(self.vault.as_ref(), ws, id).await?;

        Ok(())
    }

    /// [`authorize_item_attach`] on this struct's ports.
    pub async fn authorize_item_attach(
        &self,
        caller: &Caller,
        ws: WorkspaceId,
        id: VaultItemId,
        what: &str,
    ) -> ApiResult<()> {
        attach_check(self.bindings.as_ref(), self.vault.as_ref(), caller, ws, id, what).await
    }

    /// [`open_item_in`] on the vault port: the password of an item the
    /// caller was already checked for.
    pub async fn open_item(
        &self,
        envelope: &forge_secrets::Envelope,
        ws: WorkspaceId,
        id: VaultItemId,
    ) -> ApiResult<Vec<u8>> {
        open_item_in(self.vault.as_ref(), envelope, ws, id).await
    }
}

/// The refusal a plain API key gets when it tries to attach a vault item.
const PLAIN_KEY_ATTACH: &str =
    "vault items can be attached only with an elevated API key or a signed-in session (`forge auth login`)";

/// Checks that `caller` may attach vault item `id` of workspace `ws` to a
/// workload, where the value goes to a node and never back to the caller
/// (service files, D-179; Swarm secrets, D-171). Like [`VaultUse::authorize_item_use`],
/// but an elevated API key (D-097) is accepted when the user behind it is a
/// platform administrator with `secret.read` (D-181). A plain API key is
/// refused. Denials are audited as `what`.
async fn authorize_item_attach(
    state: &crate::platform::Platform,
    caller: &Caller,
    ws: WorkspaceId,
    id: VaultItemId,
    what: &str,
) -> ApiResult<()> {
    attach_check(&state.store, &state.store, caller, ws, id, what).await
}

/// [`authorize_item_attach`] on the role bindings and vault ports.
async fn attach_check(
    bindings: &dyn RoleBindingRepository,
    vault: &dyn VaultRepository,
    caller: &Caller,
    ws: WorkspaceId,
    id: VaultItemId,
    what: &str,
) -> ApiResult<()> {
    require_admin_role(bindings, caller, ws, what).await?;
    let target = EntityRef::new(EntityKind::Workspace, ws);

    if caller.via_api_key() && !caller.elevated_token() {
        caller.audit_denied(what, &target, Some(ws), PLAIN_KEY_ATTACH).await;

        return Err(ApiError::forbidden(PLAIN_KEY_ATTACH));
    }

    caller.authorize(Action::SecretRead, target).await?;
    load_item(vault, ws, id).await?;

    Ok(())
}

/// Checks that `caller` may mount the vault items named `names` as service
/// files (D-179): each must exist in workspace `ws`, and using it needs the
/// same rules as [`authorize_item_attach`]. Denials are audited as `what`.
pub(in crate::api) async fn authorize_item_names(
    state: &crate::platform::Platform,
    caller: &Caller,
    ws: WorkspaceId,
    names: &[String],
    what: &str,
) -> ApiResult<()> {
    if names.is_empty() {
        return Ok(());
    }

    let items = state.store.list_vault_items(ws).await?;

    for name in names {
        let Some(item) = items.iter().find(|i| i.name == *name) else {
            return Err(bad(format!("no credential vault item is named `{name}`")));
        };

        authorize_item_attach(state, caller, ws, item.id, what).await?;
    }

    Ok(())
}
