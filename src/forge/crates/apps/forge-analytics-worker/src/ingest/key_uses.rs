//! When ingest keys were last used on nodes, kept until forge-server asks
//! (D-351): only it writes the operational database.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use forge_core::Timestamp;
use forge_core::analytics::KeyUse;

/// Most keys handed out at once; the rest wait for the next request.
const MAX_TAKEN: usize = 10_000;

/// Token hash → last use. Only keys of the pushed maps get here, so it never
/// holds more than those.
#[derive(Debug, Default)]
pub struct KeyUses(Mutex<HashMap<String, Timestamp>>);

impl KeyUses {
    /// Keeps the later time of each key.
    pub fn record(&self, uses: HashMap<String, Timestamp>) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);

        for (key, at) in uses {
            kept.entry(key).and_modify(|t| *t = at.max(*t)).or_insert(at);
        }
    }

    /// Hands out what was recorded since the last call. A reply that gets
    /// lost is not sent again: the key's next use reports it.
    pub fn take(&self) -> Vec<KeyUse> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let keys: Vec<String> = kept.keys().take(MAX_TAKEN).cloned().collect();

        keys.into_iter()
            .filter_map(|k| kept.remove_entry(&k))
            .map(|(token_hash, at)| KeyUse { token_hash, at })
            .collect()
    }
}
