//! Recorded commands waiting for the agent.

use std::collections::VecDeque;

use forge_proto::messages::{MAX_SESSION_COMMANDS, SessionCommand};

/// Most commands kept while Forge cannot be reached; the oldest go first.
const KEEP: usize = 5_000;

/// Commands in the order they were recorded.
#[derive(Debug)]
pub(super) struct Buffer {
    /// Names this run of the helper: its sequence starts again at 1.
    run: String,
    next: u64,
    kept: VecDeque<SessionCommand>,
    /// Commands dropped because the buffer was full, not yet reported.
    dropped: u32,
}

impl Buffer {
    pub(super) fn new(run: String) -> Self {
        Self { run, next: 1, kept: VecDeque::new(), dropped: 0 }
    }

    pub(super) fn push(&mut self, mut c: SessionCommand) {
        c.run.clone_from(&self.run);
        c.seq = self.next;
        self.next += 1;

        if self.kept.len() >= KEEP
            && let Some(old) = self.kept.pop_front()
        {
            self.dropped = self.dropped.saturating_add(old.skipped).saturating_add(1);
        }

        c.skipped = c.skipped.saturating_add(std::mem::take(&mut self.dropped));
        self.kept.push_back(c);
    }

    /// Forgets what the agent delivered (`after` of this `run`) and returns
    /// the next commands, oldest first.
    pub(super) fn after(&mut self, run: &str, after: u64) -> Vec<SessionCommand> {
        if run == self.run {
            while self.kept.front().is_some_and(|c| c.seq <= after) {
                self.kept.pop_front();
            }
        }

        self.kept.iter().take(MAX_SESSION_COMMANDS).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_stays_until_it_was_delivered() {
        let mut b = Buffer::new("r1".into());

        for _ in 0..3 {
            b.push(SessionCommand::default());
        }

        let seqs = |v: Vec<SessionCommand>| v.iter().map(|c| c.seq).collect::<Vec<_>>();
        assert_eq!(seqs(b.after("", 0)), [1, 2, 3]);
        assert_eq!(seqs(b.after("older-run", 9)), [1, 2, 3], "a cursor of another run counts for nothing");
        assert_eq!(seqs(b.after("r1", 2)), [3]);
        assert_eq!(seqs(b.after("r1", 3)), Vec::<u64>::new());
    }

    #[test]
    fn a_full_buffer_says_how_much_is_missing() {
        let mut b = Buffer::new("r1".into());

        for _ in 0..KEEP + 2 {
            b.push(SessionCommand::default());
        }

        let missing: u32 = b.kept.iter().map(|c| c.skipped).sum();
        assert_eq!((b.kept.len(), missing), (KEEP, 2));
    }
}
