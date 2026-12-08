use axum::http::StatusCode;
use forge_core::DomainError;

use super::user_lookup_error;

#[test]
fn only_a_missing_user_is_not_found() {
    assert_eq!(user_lookup_error(DomainError::NotFound("user".into())).status, StatusCode::NOT_FOUND);
    assert_eq!(
        user_lookup_error(DomainError::Internal("database is locked".into())).status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}
