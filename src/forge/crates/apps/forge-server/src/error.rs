//! API error type: maps domain errors to RFC 9457 problem responses without
//! leaking internals.

use crate::error_codes;
use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use forge_core::DomainError;
use forge_identity::IdentityError;
use serde_json::json;

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self { status, code, message: message.into() }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, error_codes::BAD_REQUEST, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, error_codes::UNAUTHENTICATED, "authentication required")
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, error_codes::FORBIDDEN, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, error_codes::NOT_FOUND, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, error_codes::CONFLICT, message)
    }

    /// 429: too many attempts; try again later.
    pub fn throttled(message: impl Into<String>) -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, error_codes::THROTTLED, message)
    }

    /// 403: the action needs a fresh second factor first.
    pub fn step_up_required(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, error_codes::STEP_UP_REQUIRED, message)
    }

    /// A 500 that logs `e` and tells the client only "internal error".
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!(error = %e, "internal error");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, error_codes::INTERNAL, "internal error")
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

/// Error code: analytics is off in `forge.toml`.
pub const ERR_ANALYTICS_OFF: &str = "analytics_off";
/// Error code: the analytics worker process is not running (D-141).
pub const ERR_ANALYTICS_WORKER_DOWN: &str = "analytics_worker_down";
/// Error code: the analytics worker binary is not installed (no worker can run).
pub const ERR_ANALYTICS_WORKER_MISSING: &str = "analytics_worker_missing";
/// Error code: the analytics database is unreachable or refused.
pub const ERR_ANALYTICS_UNAVAILABLE: &str = "analytics_unavailable";
/// Error code: the log ingest queue is full.
pub const ERR_INGEST_BUSY: &str = "ingest_busy";
/// Error code: the analytics engine is short of disk.
pub const ERR_INGEST_DISK_LOW: &str = "ingest_disk_low";
/// Error code: a feature needs a pinned public address (D-167).
pub const ERR_NO_PUBLIC_ADDRESS: &str = "no_public_address";
/// Error code: another site in the workspace already serves a domain.
pub const ERR_DOMAIN_TAKEN: &str = "domain_taken";
/// Error code: every log search slot is in use.
pub const ERR_SEARCH_BUSY: &str = "search_busy";

impl From<forge_core::analytics::AnalyticsError> for ApiError {
    fn from(e: forge_core::analytics::AnalyticsError) -> Self {
        use forge_core::analytics::AnalyticsError as A;
        let busy = |code, message: String| ApiError::new(StatusCode::SERVICE_UNAVAILABLE, code, message);

        match e {
            A::Off => {
                busy(ERR_ANALYTICS_OFF, "analytics is off on this server; set [analytics] engine in forge.toml".into())
            }
            A::WorkerDown => {
                busy(ERR_ANALYTICS_WORKER_DOWN, "the analytics worker is not running; retry shortly".into())
            }
            // The path stays out of the body: ingest senders get this error too.
            // Admins see it in the analytics status and the server log.
            A::WorkerMissing(_) => busy(
                ERR_ANALYTICS_WORKER_MISSING,
                "analytics unavailable: the forge-analytics-worker binary is not installed next to forge-server; the server log and Settings > Analytics name the path it looks in".into(),
            ),
            A::Unavailable(m) => {
                // The reason names internals (hosts, paths): logged, not sent.
                tracing::warn!(reason = %m, "analytics is unavailable");
                busy(ERR_ANALYTICS_UNAVAILABLE, "analytics is unavailable".to_owned())
            }
            A::Busy => busy(ERR_INGEST_BUSY, "too many log batches are waiting to be stored; retry shortly".into()),
            A::DiskLow => busy(ERR_INGEST_DISK_LOW, "the analytics database is low on disk space; retry later".into()),
            A::SearchBusy => busy(ERR_SEARCH_BUSY, "too many log searches or exports are running; retry shortly".into()),
            A::Invalid(m) | A::BadBody(m) => ApiError::bad_request(m),
        }
    }
}

impl From<DomainError> for ApiError {
    fn from(e: DomainError) -> Self {
        match e {
            DomainError::NotFound(m) => Self::not_found(m),
            DomainError::Conflict(m) => Self::new(StatusCode::CONFLICT, error_codes::CONFLICT, m),
            DomainError::Invalid(m) => Self::new(StatusCode::UNPROCESSABLE_ENTITY, error_codes::INVALID, m),
            DomainError::Denied(m) => Self::forbidden(m),
            DomainError::StepUpRequired(m) => Self::step_up_required(m),
            DomainError::Unauthenticated => Self::unauthorized(),
            DomainError::LeaseLost(_) | DomainError::Internal(_) => Self::internal(e),
        }
    }
}

impl From<forge_nodes::NodesError> for ApiError {
    fn from(e: forge_nodes::NodesError) -> Self {
        match e {
            forge_nodes::NodesError::BadRequest(m) => Self::bad_request(m),
            forge_nodes::NodesError::Throttled(m) => Self::throttled(m),
            forge_nodes::NodesError::NodesRefused { cause, refused, of } => {
                let mut err = Self::from(cause);
                err.message = format!("{} ({refused} of {of} nodes refused)", err.message);

                err
            }
            forge_nodes::NodesError::Domain(e) => e.into(),
        }
    }
}

impl From<forge_ingress::IngressError> for ApiError {
    fn from(e: forge_ingress::IngressError) -> Self {
        match e {
            forge_ingress::IngressError::BadRequest(m) => Self::bad_request(m),
            forge_ingress::IngressError::Domain(e) => e.into(),
        }
    }
}

impl From<IdentityError> for ApiError {
    fn from(e: IdentityError) -> Self {
        match e {
            IdentityError::InvalidCredentials => {
                Self::new(StatusCode::UNAUTHORIZED, error_codes::INVALID_CREDENTIALS, "invalid email or password")
            }
            IdentityError::MfaRequired => {
                Self::new(StatusCode::UNAUTHORIZED, error_codes::MFA_REQUIRED, "a one-time code is required")
            }
            IdentityError::PasskeyRequired => Self::new(
                StatusCode::UNAUTHORIZED,
                error_codes::PASSKEY_REQUIRED,
                "this account has a passkey: verify it to continue",
            ),
            IdentityError::InvalidMfa => {
                Self::new(StatusCode::UNAUTHORIZED, error_codes::INVALID_MFA, "invalid one-time code")
            }
            IdentityError::Disabled => Self::new(StatusCode::FORBIDDEN, error_codes::DISABLED, "account disabled"),
            IdentityError::InvalidGrant(m) => Self::new(StatusCode::BAD_REQUEST, error_codes::INVALID_GRANT, m),
            IdentityError::InvalidRequest(m) => Self::bad_request(m),
            IdentityError::Provider(m) => {
                tracing::warn!(error = %m, "identity provider error");
                Self::new(StatusCode::BAD_GATEWAY, error_codes::PROVIDER_ERROR, "identity provider error")
            }
            IdentityError::InvalidRedirect(m) => {
                Self::new(StatusCode::BAD_REQUEST, error_codes::INVALID_REDIRECT_URI, m)
            }
            IdentityError::Throttled => {
                Self::new(StatusCode::TOO_MANY_REQUESTS, error_codes::THROTTLED, "too many requests; try later")
            }
            IdentityError::InvalidTarget => Self::new(
                StatusCode::BAD_REQUEST,
                error_codes::INVALID_TARGET,
                "this client cannot request that resource",
            ),
            IdentityError::Store(d) => d.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({
            "type": format!("https://docs.orbyn.dev/errors/{}", self.code),
            "title": self.code,
            "status": self.status.as_u16(),
            "detail": self.message,
        });
        let mut resp = (self.status, Json(body)).into_response();
        resp.headers_mut()
            .insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/problem+json"));

        if self.code == "step_up_required" {
            // RFC 9470: the client may raise the authentication level and retry
            // (POST /api/v1/auth/step-up with a one-time code).
            resp.headers_mut().insert(
                axum::http::header::WWW_AUTHENTICATE,
                axum::http::HeaderValue::from_static(
                    "Bearer error=\"insufficient_user_authentication\", \
                     error_description=\"multi-factor authentication required\", acr_values=\"mfa\"",
                ),
            );
        }

        resp
    }
}
