//! The bounded line buffer, the pending batch and the committed cursors.

use std::collections::{BTreeMap, HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::{Batch, Line};

/// Most lines buffered in the helper.
pub const MAX_BUFFER_LINES: usize = 20_000;
/// Most bytes of lines buffered in the helper.
pub const MAX_BUFFER_BYTES: usize = 16 * 1024 * 1024;
/// Most containers with a stored cursor.
pub const MAX_CURSORS: usize = 4_096;

/// Committed cursors: per container id, the timestamp (ns) of the last line
/// the server stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursors(pub BTreeMap<String, i64>);

impl Cursors {
    /// Moves `id`'s cursor forward to `ts` (never back).
    pub fn advance(&mut self, id: &str, ts: i64) {
        let e = self.0.entry(id.to_owned()).or_insert(ts);
        *e = (*e).max(ts);

        // Bounded: the oldest positions go first.
        while self.0.len() > MAX_CURSORS {
            let Some(oldest) = self.0.iter().min_by_key(|(_, t)| **t).map(|(k, _)| k.clone()) else { break };
            self.0.remove(&oldest);
        }
    }
}

/// The buffer, the pending batch and the cursors.
#[derive(Debug, Default)]
pub struct Buffer {
    lines: VecDeque<Line>,
    bytes: usize,
    dropped: u64,
    seq: u64,
    pending: Option<Batch>,
    /// What the server stored.
    committed: Cursors,
    /// The newest line read per container in this run (buffered or not).
    read: HashMap<String, i64>,
}

impl Buffer {
    #[must_use]
    pub fn new(committed: Cursors) -> Self {
        Self { committed, ..Self::default() }
    }

    #[must_use]
    pub fn committed(&self) -> &Cursors {
        &self.committed
    }

    /// Where following `id` resumes: after the newest line read or stored.
    #[must_use]
    pub fn resume_after(&self, id: &str) -> Option<i64> {
        match (self.committed.0.get(id), self.read.get(id)) {
            (Some(a), Some(b)) => Some(*a.max(b)),
            (a, b) => a.or(b).copied(),
        }
    }

    /// Adds a line unless it is at or before `id`'s resume point (already
    /// read or stored); drops the oldest lines when full. Returns whether
    /// it was taken.
    pub fn push(&mut self, line: Line) -> bool {
        if self.resume_after(&line.container.id).is_some_and(|t| line.ts_ns <= t) {
            return false;
        }

        self.read.insert(line.container.id.clone(), line.ts_ns);
        self.bytes += line.line.len();
        self.lines.push_back(line);

        while self.lines.len() > MAX_BUFFER_LINES || self.bytes > MAX_BUFFER_BYTES {
            let Some(old) = self.lines.pop_front() else { break };
            self.bytes -= old.line.len();
            self.dropped += 1;
        }

        true
    }

    /// Applies `ack` and returns the batch to send: the pending one again,
    /// or a new one of at most `max` lines. Returns whether the committed
    /// cursors changed (to be saved).
    pub fn take(&mut self, ack: u64, max: usize) -> (Option<Batch>, bool) {
        let mut changed = false;

        if ack != 0
            && let Some(p) = self.pending.take_if(|p| p.seq == ack)
        {
            for l in &p.lines {
                self.committed.advance(&l.container.id, l.ts_ns);
            }

            changed = !p.lines.is_empty();
        }

        if self.pending.is_none() && (!self.lines.is_empty() || self.dropped > 0) {
            let n = self.lines.len().min(max);
            let lines: Vec<Line> = self.lines.drain(..n).collect();
            self.bytes -= lines.iter().map(|l| l.line.len()).sum::<usize>();
            self.seq += 1;
            self.pending = Some(Batch { seq: self.seq, lines, dropped: std::mem::take(&mut self.dropped) });
        }

        (self.pending.clone(), changed)
    }

    /// Drops what is buffered and pending (collection turned off).
    pub fn clear(&mut self) {
        self.lines.clear();
        self.bytes = 0;
        self.dropped = 0;
        self.pending = None;
        self.read.clear();
    }

    /// Forgets a removed container.
    pub fn forget(&mut self, id: &str) -> bool {
        self.read.remove(id);
        self.committed.0.remove(id).is_some()
    }
}
