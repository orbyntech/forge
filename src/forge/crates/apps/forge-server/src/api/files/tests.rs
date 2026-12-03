use axum::http::StatusCode;
use forge_files::FileError;

use super::*;

#[test]
fn disposition_is_safe() {
    let h = disposition("r\u{e9}sum\u{e9} \"x\"\r\n.txt");
    let s = h.to_str().unwrap_or_default();
    assert!(s.starts_with("attachment; filename=\"r_sum__"));
    assert!(s.contains("filename*=UTF-8''r%C3%A9sum%C3%A9%20%22x%22.txt"));
    assert!(!s.contains('\r') && !s.contains('\n'));
}

#[test]
fn service_errors_map_to_statuses() {
    assert_eq!(api_error(FileError::NotFound("x".into())).status, StatusCode::NOT_FOUND);
    assert_eq!(api_error(FileError::Conflict("x".into())).status, StatusCode::CONFLICT);
    assert_eq!(api_error(FileError::StepUp("x".into())).code, "step_up_required");
    assert_eq!(api_error(FileError::Outdated).status, StatusCode::NOT_IMPLEMENTED);
    assert_eq!(api_error(FileError::Busy("x".into())).status, StatusCode::TOO_MANY_REQUESTS);
}
