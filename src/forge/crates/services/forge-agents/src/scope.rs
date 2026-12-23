//! The projects and environments a connection is limited to (D-295).
//!
//! An environment is in scope when the scope names it or its project, read
//! from Forge's records at each call, so a new environment of a named
//! project is covered and a moved environment follows its new project. A
//! target Forge cannot name is outside every scope.

use forge_core::model::ConnectionScope;
use forge_core::{DomainError, DomainResult};

/// Checks a scope's shape before any id in it is looked up: not empty, and
/// no more than [`ConnectionScope::MAX_ENTRIES`] entries.
pub fn check_shape(scope: &ConnectionScope) -> DomainResult<()> {
    if scope.is_empty() {
        return Err(DomainError::Invalid("choose at least one project or environment".into()));
    }

    if scope.projects.len() + scope.environments.len() > ConnectionScope::MAX_ENTRIES {
        return Err(DomainError::Invalid(format!(
            "a scope names at most {} projects and environments",
            ConnectionScope::MAX_ENTRIES
        )));
    }

    Ok(())
}

/// The error for an id that is missing or in another workspace: both read
/// the same, so a scope never shows which ids exist elsewhere.
#[must_use]
pub fn unknown_entry() -> DomainError {
    DomainError::Invalid("the scope names an unknown project or environment".into())
}

#[cfg(test)]
mod tests {
    use forge_core::{EnvironmentId, ProjectId};

    use super::*;

    #[test]
    fn a_scope_is_never_empty_and_stays_bounded() {
        assert!(check_shape(&ConnectionScope::default()).is_err());
        assert!(check_shape(&ConnectionScope { projects: vec![ProjectId::new()], environments: vec![] }).is_ok());

        let many = ConnectionScope {
            projects: (0..30).map(|_| ProjectId::new()).collect(),
            environments: (0..21).map(|_| EnvironmentId::new()).collect(),
        };

        assert!(check_shape(&many).is_err());
    }
}
