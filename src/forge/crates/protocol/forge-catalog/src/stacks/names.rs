//! Stack, service and project names.

use super::*;

/// Stack and environment names on disk and in project names: `[a-z0-9][a-z0-9_-]{0,62}`.
#[must_use]
pub fn valid_stack_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && (s.as_bytes()[0].is_ascii_lowercase() || s.as_bytes()[0].is_ascii_digit())
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Compose service names: `[a-zA-Z0-9][a-zA-Z0-9_.-]{0,62}`.
#[must_use]
pub fn valid_service_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// The Compose project name of a stack: `forge-<environment>-<stack>`.
#[must_use]
pub fn project_name(environment: &str, stack: &str) -> String {
    format!("forge-{environment}-{stack}")
}

/// Valid project names (as built by [`project_name`]).
#[must_use]
pub fn valid_project(s: &str) -> bool {
    s.starts_with("forge-")
        && s.len() <= 140
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// The default directory of a stack on a node.
#[must_use]
pub fn default_dir(environment: &str, stack: &str) -> String {
    format!("{STACKS_DIR}/{environment}/{stack}")
}
