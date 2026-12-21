//! Where a change lands, as far as Forge can tell (D-287).
//!
//! A change an agent asks for in `auto` mode runs directly only when Forge
//! can show that it touches no protected environment. The answer comes from
//! Forge's own records (the stack's or service's environment and that
//! environment's `protected` flag), never from the agent's arguments or a
//! name.

use forge_core::EnvironmentId;
use serde::{Deserialize, Serialize};

/// Where a change lands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", rename_all = "snake_case")]
pub enum Target {
    /// One environment that is not protected.
    Unprotected { environment: EnvironmentId },
    /// One protected (production) environment.
    Protected { environment: EnvironmentId },
    /// Forge cannot name a single environment (a job, a missing stack, a
    /// tool with no environment): treated like production.
    Unknown,
}

impl Target {
    /// Whether the change may run without a person in `auto` mode.
    #[must_use]
    pub const fn auto_safe(&self) -> bool {
        matches!(self, Self::Unprotected { .. })
    }

    /// The environment named, if any.
    #[must_use]
    pub const fn environment(&self) -> Option<EnvironmentId> {
        match self {
            Self::Unprotected { environment } | Self::Protected { environment } => Some(*environment),
            Self::Unknown => None,
        }
    }

    /// What an approval's summary says about the target.
    #[must_use]
    pub const fn note(&self) -> &'static str {
        match self {
            Self::Protected { .. } => " (protected environment)",
            Self::Unknown => " (environment not known)",
            Self::Unprotected { .. } => "",
        }
    }
}

/// What a tool's target is keyed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// The id names a stack.
    Stack,
    /// The id names a service.
    Service,
    /// No resolver: every change of this tool counts as [`Target::Unknown`].
    None,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_unprotected_environment_is_auto_safe() {
        let e = EnvironmentId::new();

        assert!(Target::Unprotected { environment: e }.auto_safe());
        assert!(!Target::Protected { environment: e }.auto_safe());
        assert!(!Target::Unknown.auto_safe());
    }

    #[test]
    fn targets_round_trip_in_the_stored_request() {
        let e = EnvironmentId::new();

        for t in [Target::Unprotected { environment: e }, Target::Protected { environment: e }, Target::Unknown] {
            let v = serde_json::to_value(&t).unwrap();
            assert_eq!(serde_json::from_value::<Target>(v).ok(), Some(t));
        }
    }
}
