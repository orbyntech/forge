//! `GET /api/v1/audit/export?format=csv|ndjson&…`: the audit entries the
//! filters of `/audit/page` match, newest first, streamed as a download of
//! at most 100 000 rows (`forge_audit::MAX_EXPORT_ROWS`).
//!
//! Needs `audit.read` on the workspace's audit log (the platform without a
//! workspace). Every export, a refusal included, is itself audited as
//! `audit.export` with its filters, so who took a copy of the log is on
//! record.

use axum::body::{Body, Bytes};
use axum::extract::{Query, RawQuery, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use forge_audit::ExportFormat;
use forge_core::{Action, EntityKind, EntityRef, WorkspaceId, audit_actions};
use serde::Deserialize;
use serde_json::Value;

use super::audit::{AuditQuery, filter_of};
use crate::api::areas::AdminState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportQuery {
    /// `csv` or `ndjson` (default `csv`).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub format: Option<ExportFormat>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Action prefixes, comma-separated or repeated, as on `/audit/page`.
    /// Read from the raw query string, so repeated keys work.
    #[serde(skip_deserializing)]
    pub action: Option<String>,
    /// Only entries whose actor contains this, case-insensitive.
    #[serde(default)]
    pub actor: Option<String>,
    /// Free text over action, actor, resource and details.
    #[serde(default)]
    pub q: Option<String>,
    /// Only `success`, `denied` or `failure`.
    #[serde(default)]
    pub outcome: Option<String>,
    /// Only entries at or after this time (epoch ms).
    #[serde(default)]
    pub since: Option<i64>,
    /// Only entries before this time (epoch ms, exclusive).
    #[serde(default)]
    pub until: Option<i64>,
    /// Only entries whose resource contains this, case-insensitive.
    #[serde(default)]
    pub resource: Option<String>,
}

impl ExportQuery {
    /// The same filters as `/audit/page` reads them.
    fn as_page_query(&self) -> AuditQuery {
        AuditQuery {
            workspace: self.workspace,
            limit: None,
            // Always `None` here: `filter_of` reads the actions from the raw query.
            action: self.action.clone(),
            actor: self.actor.clone(),
            q: self.q.clone(),
            outcome: self.outcome.clone(),
            since: self.since,
            until: self.until,
            resource: self.resource.clone(),
            before: None,
            total: None,
            buckets: None,
        }
    }

    /// The filters as recorded in the export's audit entry (no free text
    /// beyond what the caller typed; nothing secret is in an audit filter).
    fn audit_details(&self, format: ExportFormat, actions: Option<&str>) -> Value {
        let text = |v: &Option<String>| Value::from(v.clone());
        let fields = [
            ("format", Value::from(format.extension())),
            ("workspace", Value::from(self.workspace.map(|w| w.to_string()))),
            ("action", Value::from(actions)),
            ("actor", text(&self.actor)),
            ("q", text(&self.q)),
            ("outcome", text(&self.outcome)),
            ("since", Value::from(self.since)),
            ("until", Value::from(self.until)),
            ("resource", text(&self.resource)),
        ];

        Value::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
}

/// `GET /api/v1/audit/export`: the matching entries as a CSV or NDJSON file.
pub async fn export(
    State(state): State<AdminState>,
    caller: Caller,
    Query(q): Query<ExportQuery>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Response> {
    let format = q.format.unwrap_or(ExportFormat::Csv);

    let scope = match q.workspace {
        Some(ws) => EntityRef::new(EntityKind::AuditLog, ws),
        None => EntityRef::platform(),
    };

    let actions: Vec<String> = url::form_urlencoded::parse(raw.as_deref().unwrap_or("").as_bytes())
        .filter(|(k, _)| k == "action")
        .map(|(_, v)| v.into_owned())
        .collect();
    let details = q.audit_details(format, Some(actions.join(",")).filter(|a| !a.is_empty()).as_deref());

    if !caller.can(Action::AuditRead, scope.clone()).await {
        caller.audit_denied(audit_actions::AUDIT_EXPORT, &scope, q.workspace, Action::AuditRead.as_str()).await;

        return Err(ApiError::forbidden("audit.read is needed to export the log"));
    }

    // An unknown outcome matches nothing: the export holds only its header.
    let filter = filter_of(&q.as_page_query(), raw.as_deref(), 1)?;
    caller.audit(audit_actions::AUDIT_EXPORT, &scope, q.workspace, details).await;

    let body = match filter {
        Some(f) => {
            let export = state.audit.export(f, format);
            let stream = futures::stream::unfold(Some(export), |next| async move {
                let mut export = next?;

                match export.next_chunk().await {
                    Ok(Some(chunk)) => Some((Ok::<_, std::io::Error>(Bytes::from(chunk)), Some(export))),
                    Ok(None) => None,
                    // The status line is sent already: end the download
                    // with an error, so the client sees it cut short.
                    Err(e) => {
                        tracing::warn!(error = %e, "audit export stopped");
                        Some((Err(std::io::Error::other(e.to_string())), None))
                    }
                }
            });

            // Fused: a consumer that polls again after the end gets None.
            Body::from_stream(futures::StreamExt::fuse(stream))
        }
        None if format == ExportFormat::Csv => {
            Body::from(format!("{}{}\n", forge_audit::BYTE_ORDER_MARK, forge_audit::CSV_HEADER))
        }
        None => Body::empty(),
    };

    let mut out = body.into_response();
    let h = out.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(format.content_type()));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));

    let name = format!("attachment; filename=\"forge-audit-{}.{}\"", state.clock.now().0, format.extension());

    if let Ok(v) = HeaderValue::from_str(&name) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }

    Ok(out)
}
