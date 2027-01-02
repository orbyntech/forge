//! More time on a node after an access window closes (D-336).

use std::time::Duration;

use forge_core::access_windows::AccessTimes;
use forge_core::permissions::ProfileAssignment;
use forge_core::remote_requests::RemoteRequest;
use forge_core::{EntityRef, ProfileAssignmentId, Timestamp};

/// How long after a window closed more time can still be asked for.
const LATE: i64 = 60 * 60 * 1_000;

/// The assignment whose window gives the access that ends, or ended within
/// the last hour. `None`: nothing to extend.
#[must_use]
pub fn to_extend(times: &AccessTimes, now: Timestamp) -> Option<ProfileAssignmentId> {
    if times.standing {
        return None;
    }

    let open = times.open.iter().filter(|o| o.window.is_some()).max_by_key(|o| o.ends_at.0).map(|o| o.assignment);
    let closed = times.closed.iter().filter_map(|c| c.closed_at.map(|at| (at.0, c.assignment)));

    open.or_else(|| closed.filter(|(at, _)| now.0 - at <= LATE).max_by_key(|(at, _)| *at).map(|(_, id)| id))
}

/// What an approved request gives: the same profile, for the requester
/// alone, on that one node, for the minutes asked for. `None` when the
/// request is for something else.
#[must_use]
pub fn extended(
    from: &ProfileAssignment,
    request: &RemoteRequest,
    by: String,
    now: Timestamp,
) -> Option<ProfileAssignment> {
    let (server, minutes) = request.wanted.server_id.zip(request.wanted.minutes)?;

    (request.wanted.assignment == Some(from.id)).then(|| ProfileAssignment {
        id: ProfileAssignmentId::new(),
        user_id: Some(request.wanted.requester),
        group_id: None,
        profile_id: from.profile_id,
        scope: EntityRef::server(server),
        expires_at: Some(now.plus(Duration::from_secs(u64::from(minutes) * 60))),
        window: None,
        created_by: by,
        created_at: now,
    })
}
