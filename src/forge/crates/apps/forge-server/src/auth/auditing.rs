//! What a caller did, in the audit log.

use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::{EntityRef, WorkspaceId};
use serde_json::Value;

use super::{Caller, SignIn};
use crate::error::{ApiError, ApiResult};

impl Caller {
    /// Records a successful mutating action.
    pub async fn audit(&self, action: &str, resource: &EntityRef, workspace: Option<WorkspaceId>, details: Value) {
        self.record(action, resource, workspace, AuditOutcome::Success, details).await;
    }

    /// Records what is about to happen, and fails when that cannot be
    /// stored: for a terminal or a command on a node, which must not run
    /// without its entry (D-332).
    pub async fn audit_first(
        &self,
        action: &str,
        resource: &EntityRef,
        workspace: Option<WorkspaceId>,
        details: Value,
    ) -> ApiResult<()> {
        self.append(action, resource, workspace, AuditOutcome::Success, details).await.map_err(|e| {
            tracing::error!(error = %e, action, "refused: its audit entry could not be stored");
            ApiError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                crate::error_codes::INTERNAL,
                "nothing was run: its audit entry could not be stored. Try again, or ask an administrator to check \
                 the server's database and disk",
            )
        })
    }

    /// Records a refused mutating action with the reason.
    pub async fn audit_denied(&self, action: &str, resource: &EntityRef, workspace: Option<WorkspaceId>, reason: &str) {
        self.record(action, resource, workspace, AuditOutcome::Denied, serde_json::json!({ "reason": reason })).await;
    }

    /// Records an allowed action that failed where it took effect (e.g. a node
    /// refused it), with the error.
    pub async fn audit_failed(
        &self,
        action: &str,
        resource: &EntityRef,
        workspace: Option<WorkspaceId>,
        details: Value,
        error: &str,
    ) {
        let mut details = if details.is_object() { details } else { serde_json::json!({}) };
        details["error"] = Value::from(error);
        self.record(action, resource, workspace, AuditOutcome::Failure, details).await;
    }

    /// Appends an entry; a failure is logged and the action goes on.
    pub(super) async fn record(
        &self,
        action: &str,
        resource: &EntityRef,
        workspace: Option<WorkspaceId>,
        outcome: AuditOutcome,
        details: Value,
    ) {
        if let Err(e) = self.append(action, resource, workspace, outcome, details).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }

    async fn append(
        &self,
        action: &str,
        resource: &EntityRef,
        workspace: Option<WorkspaceId>,
        outcome: AuditOutcome,
        details: Value,
    ) -> forge_core::DomainResult<()> {
        let mut details = if details.is_null() { Value::Object(serde_json::Map::new()) } else { details };

        // Calls made by an AI connector name it, and its mode, in the audit log.
        if let (Some(c), Value::Object(m)) = (&self.session.connection, &mut details) {
            m.insert(
                "via".into(),
                serde_json::json!({ "connector": c.client_name, "client_id": c.client_id, "connection": c.id, "mode": c.mode }),
            );
        }

        if let (Some(v), Value::Object(m)) = (&self.via, &mut details) {
            m.insert("via".into(), v.clone());
        }

        // Calls made with an API key or service-account token name it.
        if let (SignIn::ApiKey(id), Value::Object(m)) = (&self.sign_in, &mut details) {
            m.entry("token_id").or_insert_with(|| Value::from(id.as_str()));
            m.insert("elevated".into(), Value::from(self.elevated_token));
        }

        let ev = AuditEvent::new(self.principal(), action, resource, outcome)
            .in_org(workspace)
            .with_details(details)
            .with_source_ip(self.source_ip.clone());

        self.state.audit.append(ev).await.map(|_| ())
    }
}
