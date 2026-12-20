//! The caller of a webhook delivery (D-159).

use forge_core::Principal;
use forge_core::model::SessionKind;
use forge_identity::AuthenticatedSession;

use super::Caller;
use crate::error::ApiError;
use crate::state::AppState;

/// A caller for a webhook delivery (D-159): the webhook's creator, never
/// MFA-verified (MFA-guarded actions are refused), audited as the webhook.
/// `None` when the creator is gone or disabled.
async fn webhook_caller(
    state: &AppState,
    creator: &Principal,
    webhook: forge_core::WebhookId,
) -> Result<Option<Caller>, ApiError> {
    use forge_core::ports::UserRepository;
    let Principal::User(user_id) = creator;
    let Ok(user) = state.store.get_user(*user_id).await else { return Ok(None) };
    if user.disabled {
        return Ok(None);
    }

    let now = state.clock.now();
    let session = forge_core::model::Session {
        id_hash: format!("webhook:{webhook}"),
        user_id: user.id,
        kind: SessionKind::Bearer,
        csrf_hash: None,
        refresh_hash: None,
        mfa: false,
        created_at: now,
        expires_at: now,
        connection_id: None,
    };

    Ok(Some(Caller {
        sign_in: super::SignIn::Session(session.id_hash.clone()),
        session: AuthenticatedSession { user, session, connection: None },
        state: state.clone(),
        via: Some(serde_json::json!({ "webhook": webhook })),
        factor_verified: false,
        elevated_token: false,
        ceiling: None,
        // The delivery's address is recorded by the hook handler.
        source_ip: None,
    }))
}

/// Mints webhook callers for the deploy-hook handler, which takes the
/// workloads area's state and so cannot reach the [`AppState`] a [`Caller`]
/// holds (S4). It wraps that state privately and does nothing else.
#[derive(Debug, Clone)]
pub struct WebhookCallers(AppState);

impl WebhookCallers {
    /// The caller for a delivery to `webhook`, made by `creator`; see
    /// [`webhook_caller`].
    pub(crate) async fn get(
        &self,
        creator: &Principal,
        webhook: forge_core::WebhookId,
    ) -> Result<Option<Caller>, ApiError> {
        webhook_caller(&self.0, creator, webhook).await
    }
}

impl axum::extract::FromRef<AppState> for WebhookCallers {
    fn from_ref(state: &AppState) -> Self {
        Self(state.clone())
    }
}
