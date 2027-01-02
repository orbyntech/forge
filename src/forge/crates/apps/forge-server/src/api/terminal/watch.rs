//! What an open session keeps needing: the sign-in, the access and the login
//! grant. When an access window closes (D-335), a shell is warned and then
//! closed at that moment; a command may finish.

use std::time::Duration;

use forge_core::access_windows::OpenAccess;
use forge_core::{AccessRequest, Action, EntityRef, ServerId, Timestamp};
use forge_remote_policy::Login;
use serde::Serialize;
use tokio::time::Interval;

use super::RECHECK;
use crate::api::areas::Remote;
use crate::auth::Caller;

/// The reason of a session that ended with its access window.
pub(crate) const WINDOW_CLOSED: &str = "window_closed";
/// Minutes before the end at which a shell is told.
const WARN_BEFORE: [i64; 2] = [10, 1];
const MINUTE: i64 = 60_000;

/// What an open session re-checks every [`RECHECK`].
pub(crate) struct Recheck<'a> {
    pub(crate) state: &'a Remote,
    pub(crate) caller: &'a Caller,
    pub(crate) action: Action,
    pub(crate) server_id: ServerId,
    /// The account and what it is used for; `None` for a container shell
    /// through the agent, which uses no account.
    pub(crate) login: Option<Login<'a>>,
}

/// The reason of a shell that was approved for a time that passed.
pub(crate) const APPROVAL_ENDED: &str = "approval_ended";

/// Whether a session may go on.
enum Standing {
    /// Yes; `Some` when the access ends by itself.
    Holds(Option<OpenAccess>),
    /// Its window closed, and a command may run until then.
    Closed(Timestamp),
    Gone,
}

impl Recheck<'_> {
    /// Whether the person could start this now.
    pub(crate) async fn holds(&self) -> bool {
        matches!(self.standing().await, Standing::Holds(_))
    }

    /// Whether the sign-in session still exists and still allows the
    /// session's action (`terminal.open` or `container.exec`), and a login
    /// grant still covers the account.
    async fn standing(&self) -> Standing {
        let signed_in = self.state.sign_ins.still_signed_in(&self.caller.session.session, self.caller.sign_in()).await;

        let granted = match &self.login {
            Some(login) => self.state.logins.still(login).await,
            None => true,
        };

        if !signed_in || !granted {
            return Standing::Gone;
        }

        let node = EntityRef::server(self.server_id);
        let allowed = self.caller.can(self.action, node.clone()).await;
        let request = AccessRequest::new(self.caller.principal(), self.action, node, self.caller.ctx());

        match (allowed, self.state.authz.access_times(&request).await) {
            (true, Ok(times)) => Standing::Holds(times.ends().cloned()),
            (false, Ok(times)) => times.finish_by().map_or(Standing::Gone, Standing::Closed),
            (true, Err(e)) => {
                // The access itself was just confirmed; only its end is
                // not known. It is asked again at the next check.
                tracing::warn!(error = %e, "the end of an access could not be read");
                Standing::Holds(None)
            }
            (false, Err(_)) => Standing::Gone,
        }
    }
}

/// What happens to a session when its window closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AtClose {
    /// A shell ends.
    End,
    /// A command may finish.
    Finish,
}

/// Something the person should know; the session goes on.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "notice")]
pub(crate) struct Notice {
    pub(crate) message: String,
    /// When the session will be ended.
    pub(crate) ends_at: Timestamp,
}

pub(crate) enum Step {
    Go,
    Tell(Notice),
    End(&'static str),
}

/// Follows a session's right to go on.
pub(crate) struct Watch<'a> {
    check: &'a Recheck<'a>,
    at_close: AtClose,
    /// When the approval of a shell ends.
    until: Option<Timestamp>,
    next: Interval,
    /// The end that was announced, and at how many minutes before it.
    told: Option<(Timestamp, i64)>,
}

/// The mark, in minutes before the end, that has been passed.
fn mark(left: i64) -> Option<i64> {
    WARN_BEFORE.into_iter().rev().find(|m| left <= m * MINUTE)
}

/// Milliseconds until something changes for a session with `left` to go.
fn until_change(left: i64) -> i64 {
    let marks = WARN_BEFORE.into_iter().map(|m| left - m * MINUTE);

    marks.chain([left]).filter(|ms| *ms > 0).min().unwrap_or(0)
}

fn in_minutes(left: i64) -> String {
    match (left + MINUTE - 1) / MINUTE {
        0 | 1 => "1 minute".to_owned(),
        n => format!("{n} minutes"),
    }
}

impl<'a> Watch<'a> {
    pub(crate) fn new(check: &'a Recheck<'a>, at_close: AtClose, until: Option<Timestamp>) -> Self {
        // The first look comes at once: the access may end within a minute.
        Self { check, at_close, until, next: tokio::time::interval(RECHECK), told: None }
    }

    /// Waits until it is time to look.
    pub(crate) async fn due(&mut self) {
        self.next.tick().await;
    }

    fn look_in(&mut self, ms: i64) {
        let ms = u64::try_from(ms).unwrap_or(0);

        // A little later than the moment itself, so that it has passed.
        self.next.reset_after(Duration::from_millis(ms).min(RECHECK) + Duration::from_millis(20));
    }

    pub(crate) async fn look(&mut self) -> Step {
        let standing = self.check.standing().await;
        let now = self.check.state.clock.now();

        if self.until.is_some_and(|u| u <= now) {
            return Step::End(APPROVAL_ENDED);
        }

        // Whichever ends first.
        let ends_at = match &standing {
            Standing::Holds(end) => end.as_ref().map(|e| e.ends_at).into_iter().chain(self.until).min(),
            _ => None,
        };

        match standing {
            Standing::Gone => Step::End("session_ended"),
            Standing::Closed(_) if self.at_close == AtClose::End => Step::End(WINDOW_CLOSED),
            Standing::Closed(by) if by <= now => Step::End(WINDOW_CLOSED),
            Standing::Closed(by) => {
                self.look_in(by.0 - now.0);
                let message =
                    format!("Your access window closed. This command may go on for {}.", in_minutes(by.0 - now.0));

                self.tell(message, by, 0)
            }
            Standing::Holds(_) => {
                let Some(ends_at) = ends_at else {
                    self.look_in(i64::MAX);
                    return Step::Go;
                };

                let left = ends_at.0 - now.0;
                self.look_in(until_change(left));

                match mark(left) {
                    Some(m) if self.at_close == AtClose::End => {
                        let message = format!("Your access ends in {}, and this terminal with it.", in_minutes(left));

                        self.tell(message, ends_at, m)
                    }
                    _ => Step::Go,
                }
            }
        }
    }

    /// Says it once for each end and mark.
    fn tell(&mut self, message: String, ends_at: Timestamp, mark: i64) -> Step {
        if self.told == Some((ends_at, mark)) {
            return Step::Go;
        }

        self.told = Some((ends_at, mark));

        Step::Tell(Notice { message, ends_at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_is_told_ten_minutes_and_one_minute_before() {
        let marks: Vec<_> = [11, 10, 5, 1, 0].into_iter().map(|m| mark(m * MINUTE)).collect();
        assert_eq!(marks, [None, Some(10), Some(10), Some(1), Some(1)]);
        assert_eq!(until_change(30 * MINUTE), 20 * MINUTE);
        assert_eq!(until_change(10 * MINUTE), 9 * MINUTE);
        assert_eq!(until_change(MINUTE), MINUTE);
        assert_eq!(in_minutes(9 * MINUTE + 1), "10 minutes");
    }
}
