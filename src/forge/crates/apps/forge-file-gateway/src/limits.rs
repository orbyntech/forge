//! Login throttling per client address and session slots per grant.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use russh::server::Handle;

/// Failed logins from one address before it is refused for a while.
const MAX_FAILURES: u32 = 10;
const FAILURE_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Failed-login counts per client address.
#[derive(Debug, Default)]
pub(crate) struct Throttle(Mutex<HashMap<IpAddr, (u32, Instant)>>);

impl Throttle {
    pub(crate) fn blocked(&self, ip: IpAddr) -> bool {
        let Ok(mut m) = self.0.lock() else { return true };
        m.retain(|_, (_, at)| at.elapsed() < FAILURE_WINDOW);

        m.get(&ip).is_some_and(|(n, _)| *n >= MAX_FAILURES)
    }

    pub(crate) fn fail(&self, ip: IpAddr) {
        if let Ok(mut m) = self.0.lock() {
            let e = m.entry(ip).or_insert((0, Instant::now()));
            e.0 += 1;
            e.1 = Instant::now();
        }
    }
}

/// One logged-in connection.
pub(crate) struct Conn {
    pub(crate) grant: String,
    /// Set once the login completes; used to close the connection.
    pub(crate) handle: Option<Handle>,
    /// Session channels open on it.
    channels: usize,
}

impl Conn {
    /// Slots it uses towards the grant's `max_sessions`: one from login,
    /// one per session channel after that.
    fn slots(&self) -> usize {
        self.channels.max(1)
    }
}

/// Open sessions per grant, for limits and closing. A slot is reserved at
/// login (checked and taken under one lock, so parallel logins cannot both
/// pass), and every further session channel on a connection takes another.
#[derive(Default)]
pub(crate) struct Sessions(pub(crate) Mutex<HashMap<u64, Conn>>);

impl std::fmt::Debug for Sessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sessions")
    }
}

impl Sessions {
    fn used(m: &HashMap<u64, Conn>, grant: &str) -> usize {
        m.values().filter(|c| c.grant == grant).map(Conn::slots).sum()
    }

    /// Reserves a slot for connection `id` at login; `false` at the limit.
    pub(crate) fn reserve(&self, id: u64, grant: &str, max: usize) -> bool {
        let Ok(mut m) = self.0.lock() else { return false };
        if Self::used(&m, grant) >= max {
            return false;
        }

        m.insert(id, Conn { grant: grant.to_owned(), handle: None, channels: 0 });

        true
    }

    pub(crate) fn set_handle(&self, id: u64, handle: Handle) {
        if let Ok(mut m) = self.0.lock()
            && let Some(c) = m.get_mut(&id)
        {
            c.handle = Some(handle);
        }
    }

    /// Takes a slot for a new session channel; the first one uses the slot
    /// reserved at login. `false` at the limit or for an unknown connection.
    pub(crate) fn open_channel(&self, id: u64, max: usize) -> bool {
        let Ok(mut m) = self.0.lock() else { return false };
        let Some(grant) = m.get(&id).map(|c| c.grant.clone()) else { return false };
        let extra = m.get(&id).is_some_and(|c| c.channels >= 1);
        if extra && Self::used(&m, &grant) >= max {
            return false;
        }

        if let Some(c) = m.get_mut(&id) {
            c.channels += 1;
        }

        true
    }

    pub(crate) fn close_channel(&self, id: u64) {
        if let Ok(mut m) = self.0.lock()
            && let Some(c) = m.get_mut(&id)
        {
            c.channels = c.channels.saturating_sub(1);
        }
    }

    /// Removes every connection of `grant` and returns their handles.
    pub(crate) fn take_grant(&self, grant: &str) -> Vec<Handle> {
        let Ok(mut m) = self.0.lock() else { return Vec::new() };
        let ids: Vec<u64> = m.iter().filter(|(_, c)| c.grant == grant).map(|(id, _)| *id).collect();

        ids.into_iter().filter_map(|id| m.remove(&id).and_then(|c| c.handle)).collect()
    }

    pub(crate) fn remove(&self, id: u64) {
        if let Ok(mut m) = self.0.lock() {
            m.remove(&id);
        }
    }
}
