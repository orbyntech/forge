//! Log signals: the use case behind `/api/v1/me/log-signals`.
//!
//! A signal is a user's named, saved log filter. Signals are personal, so the
//! service only checks the name, the filter and the per-user cap. Applying a
//! signal runs an ordinary log search, which authorizes `log.read` as usual.

use std::sync::Arc;

use forge_core::log_signals::{
    LogSignal, LogSignalFilter, LogSignalRepository, MAX_SIGNALS, SignalCreated, validate_name,
};
use forge_core::{Clock, DomainError, LogSignalId, UserId};

use crate::error::ApiError;

/// Audit action: a signal was saved.
pub const AUDIT_SIGNAL_CREATE: &str = "user.log_signal.create";
/// Audit action: a signal was renamed or its filter changed.
pub const AUDIT_SIGNAL_UPDATE: &str = "user.log_signal.update";
/// Audit action: a signal was deleted.
pub const AUDIT_SIGNAL_DELETE: &str = "user.log_signal.delete";

/// Why a signal request failed.
#[derive(Debug, thiserror::Error)]
pub enum SignalError {
    /// The name or the filter is not valid.
    #[error("{0}")]
    Invalid(String),
    /// The user has no signal with that id.
    #[error("log signal not found")]
    NotFound,
    /// The user has a signal with that name already.
    #[error("you already have a signal named `{0}`")]
    NameTaken(String),
    /// The user holds [`MAX_SIGNALS`] signals already.
    #[error("at most {MAX_SIGNALS} signals per user; delete one first")]
    Limit,
    #[error(transparent)]
    Store(DomainError),
}

impl From<DomainError> for SignalError {
    fn from(e: DomainError) -> Self {
        match e {
            DomainError::Invalid(m) => SignalError::Invalid(m),
            other => SignalError::Store(other),
        }
    }
}

impl From<SignalError> for ApiError {
    fn from(e: SignalError) -> Self {
        use axum::http::StatusCode;

        match e {
            SignalError::Invalid(m) => ApiError::bad_request(m),
            SignalError::NotFound => ApiError::not_found(e.to_string()),
            SignalError::NameTaken(_) => {
                ApiError::new(StatusCode::CONFLICT, crate::error_codes::SIGNAL_NAME_TAKEN, e.to_string())
            }
            SignalError::Limit => ApiError::new(StatusCode::CONFLICT, crate::error_codes::SIGNAL_LIMIT, e.to_string()),
            SignalError::Store(d) => d.into(),
        }
    }
}

#[derive(Debug)]
pub struct SignalDeps {
    pub signals: Arc<dyn LogSignalRepository>,
    pub clock: Arc<dyn Clock>,
}

#[derive(Debug)]
pub struct LogSignalService {
    signals: Arc<dyn LogSignalRepository>,
    clock: Arc<dyn Clock>,
}

/// The checked name and the normalized filter.
fn checked(name: &str, filter: &LogSignalFilter) -> Result<(String, LogSignalFilter), SignalError> {
    let name = validate_name(name)?;
    let filter = filter.normalized();
    filter.validate()?;

    Ok((name, filter))
}

impl LogSignalService {
    #[must_use]
    pub fn new(d: SignalDeps) -> Self {
        Self { signals: d.signals, clock: d.clock }
    }

    /// The user's signals by name.
    pub async fn list(&self, user: UserId) -> Result<Vec<LogSignal>, SignalError> {
        Ok(self.signals.list_signals(user).await?)
    }

    /// Saves a new signal.
    pub async fn create(&self, user: UserId, name: &str, filter: &LogSignalFilter) -> Result<LogSignal, SignalError> {
        let (name, filter) = checked(name, filter)?;
        let now = self.clock.now();
        let signal =
            LogSignal { id: LogSignalId::new(), user_id: user, name, filter, created_at: now, updated_at: now };

        match self.signals.create_signal(&signal, MAX_SIGNALS).await? {
            SignalCreated::Created => Ok(signal),
            SignalCreated::NameTaken => Err(SignalError::NameTaken(signal.name)),
            SignalCreated::Full => Err(SignalError::Limit),
        }
    }

    /// Replaces the name and filter of one of the user's signals.
    pub async fn update(
        &self,
        user: UserId,
        id: LogSignalId,
        name: &str,
        filter: &LogSignalFilter,
    ) -> Result<LogSignal, SignalError> {
        let (name, filter) = checked(name, filter)?;
        let current =
            self.signals.list_signals(user).await?.into_iter().find(|s| s.id == id).ok_or(SignalError::NotFound)?;
        let signal = LogSignal { name, filter, updated_at: self.clock.now(), ..current };

        match self.signals.update_signal(&signal).await {
            Ok(true) => Ok(signal),
            Ok(false) => Err(SignalError::NotFound),
            Err(DomainError::Conflict(_)) => Err(SignalError::NameTaken(signal.name)),
            Err(e) => Err(e.into()),
        }
    }

    /// Deletes one of the user's signals; `false` if there was none.
    pub async fn delete(&self, user: UserId, id: LogSignalId) -> Result<bool, SignalError> {
        Ok(self.signals.delete_signal(user, id).await?)
    }
}
