//! Alert rules about terminals (D-325): somebody opens one, or runs a
//! command that matches.
//!
//! These rules watch events, not a state that is measured, so they do not
//! go through the evaluator. A match opens an alarm for that rule and
//! terminal; further matches in the same terminal are added to its
//! timeline instead of sending a message each. The alarm resolves by
//! itself: when the terminal ends (`terminal.open`), or when nothing
//! matched for a while (`terminal.command`).

mod asked;
mod rule;
mod templates;
mod watch;

pub use rule::{Field, Op, TerminalCondition, TerminalRule, matching};
pub(crate) use templates::templates;
pub use watch::TerminalRules;
pub(crate) use watch::owns;

/// Somebody opened a terminal.
pub const TERMINAL_OPEN: &str = "terminal.open";
/// Somebody ran a command in a terminal.
pub const TERMINAL_COMMAND: &str = "terminal.command";

/// Somebody waits for an approval.
pub const REMOTE_REQUEST: &str = "terminal.request";
/// Somebody used break-glass.
pub const BREAK_GLASS: &str = "terminal.break_glass";
/// A session that should be recorded is not.
pub const UNRECORDED: &str = "terminal.unrecorded";

/// Whether a rule with this subject is about terminals.
#[must_use]
pub fn is_terminal(subject: &str) -> bool {
    matches!(subject, TERMINAL_OPEN | TERMINAL_COMMAND) || is_asked(subject)
}

/// Whether a rule with this subject is about approvals or break-glass. It
/// has no conditions, only nodes.
fn is_asked(subject: &str) -> bool {
    asked_for(subject).is_some()
}

/// What a rule about approvals or break-glass waits for, in words.
pub(crate) fn asked_for(subject: &str) -> Option<&'static str> {
    match subject {
        REMOTE_REQUEST => Some("an approval is asked for"),
        BREAK_GLASS => Some("break-glass is used"),
        UNRECORDED => Some("a session is not recorded"),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
