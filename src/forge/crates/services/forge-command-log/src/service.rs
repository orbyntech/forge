//! Keeps the record and tells the alert rules.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use forge_core::command_log::{
    CommandLogFilter, CommandLogRepository, CommandRow, ContainerLookup, Outcome, SentCommand, SessionKind,
    TerminalCommand, TerminalSession, TerminalWatcher,
};
use forge_core::{Clock, DomainResult, LoginGrantId, RemoteRequestId, ServerId, Timestamp, UserId, WorkspaceId};
use tokio::sync::watch;

use crate::Places;
use crate::recordings::Recordings;

/// How long commands wait until it is known whose container they ran in.
const PLACE_WAIT: Duration = Duration::from_secs(15);
const SWEEP_EVERY: Duration = Duration::from_secs(3600);
/// How often recordings are held against the space they may take.
const ROOM_EVERY: Duration = Duration::from_secs(300);
const DAY_MS: i64 = 86_400_000;

/// A terminal somebody just opened.
#[derive(Debug, Clone)]
pub struct NewTerminal {
    pub id: String,
    pub workspace_id: WorkspaceId,
    pub user_id: UserId,
    pub person: String,
    pub kind: SessionKind,
    pub client: &'static str,
    pub server_id: ServerId,
    pub login: String,
    pub container: Option<String>,
    /// Whether the node says that it records commands.
    pub recorded: bool,
    pub source_ip: Option<String>,
    pub login_grant: Option<LoginGrantId>,
    /// The approval it uses (D-336).
    pub approval: Option<RemoteRequestId>,
    /// The one command it is opened for.
    pub sent: Option<SentCommand>,
}

/// A command as a node reports it.
#[derive(Debug, Clone)]
pub struct Reported {
    /// The node's recorder run and the command's place in it.
    pub run: String,
    pub seq: u64,
    pub session: String,
    pub at: Timestamp,
    pub command: String,
    pub directory: String,
    pub account: String,
    pub typed: bool,
    pub truncated: bool,
    pub skipped: u32,
}

/// The record of terminals and their commands.
#[derive(Debug)]
pub struct CommandLog {
    pub log: Arc<dyn CommandLogRepository>,
    pub places: Places,
    pub containers: Arc<dyn ContainerLookup>,
    pub watcher: Arc<dyn TerminalWatcher>,
    pub clock: Arc<dyn Clock>,
    /// What shells showed.
    pub recordings: Recordings,
    /// Days a command is kept.
    pub keep_days: u32,
    /// Container shells whose container is being looked up.
    pub placing: Placing,
}

/// Sessions that wait for their container's place.
#[derive(Debug, Default)]
pub struct Placing(Mutex<HashMap<String, watch::Receiver<bool>>>);

impl Placing {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, watch::Receiver<bool>>) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Longest command kept, in characters.
const MAX_COMMAND: usize = 4_000;
/// The least input whose hash is kept: anything shorter may be a password,
/// and a hash lets somebody test guesses.
pub const HASHED_INPUT: u64 = 1_024;

/// A command as the history and the audit log keep it: secrets masked, cut,
/// with the length and the hash of the whole.
#[must_use]
pub fn sent(command: &str, tty: bool) -> SentCommand {
    let masked = forge_secrets::redact::text(command);
    let text = cut(masked.clone(), MAX_COMMAND);

    SentCommand {
        truncated: text.len() < masked.len(),
        text,
        length: command.len() as u64,
        sha256: forge_secrets::crypto::sha256_hex(masked.as_bytes()),
        tty,
    }
}

/// At most `max` characters.
fn cut(s: String, max: usize) -> String {
    s.chars().take(max).collect()
}

impl CommandLog {
    /// Records a terminal. A failure is logged and the terminal opens
    /// anyway, as with the audit log.
    pub async fn opened(self: &Arc<Self>, t: NewTerminal) {
        let session = match self.record(t).await {
            Ok(s) => s,
            Err(e) => return tracing::error!(error = %e, "recording a terminal failed"),
        };

        // Not in the way of the person who waits for the terminal.
        let (tx, rx) = watch::channel(false);

        if session.container.is_some() {
            self.placing.with(|p| p.insert(session.id.clone(), rx));
        }

        let log = self.clone();
        tokio::spawn(async move {
            let session = log.find_container(session).await;
            let _ = tx.send(true);
            log.placing.with(|p| p.remove(&session.id));

            if let Err(e) = log.watcher.opened(&session).await {
                tracing::error!(error = %e, session = %session.id, "alert rules did not see a terminal");
            }
        });
    }

    async fn record(&self, t: NewTerminal) -> DomainResult<TerminalSession> {
        let session = TerminalSession {
            id: t.id,
            workspace_id: t.workspace_id,
            user_id: t.user_id,
            person: t.person,
            kind: t.kind,
            client: t.client.to_owned(),
            node: self.places.node(t.server_id).await?,
            login: t.login,
            container: t.container,
            service: None,
            // For a container, until its own is known: an alert rule for one
            // environment then fires rather than miss it.
            environments: self.places.environments(t.server_id).await?,
            recorded: t.recorded,
            source_ip: t.source_ip,
            login_grant: t.login_grant,
            approval: t.approval,
            sent: t.sent,
            started_at: self.clock.now(),
            ended_at: None,
            outcome: None,
        };
        self.log.add_session(&session).await?;

        Ok(session)
    }

    /// Names the container and what it belongs to.
    async fn find_container(&self, mut s: TerminalSession) -> TerminalSession {
        let (Some(id), Ok(node)) = (s.container.clone(), s.node.id.parse::<ServerId>()) else { return s };

        let found = async {
            let c = self.containers.identify(node, &id).await?;
            let owner = self.places.owner(node, &c).await?;
            s.container = Some(c.name);

            if let Some((service, environment)) = owner {
                (s.service, s.environments) = (Some(service), vec![environment]);
            }

            self.log.set_session_place(&s).await
        };

        if let Err(e) = found.await {
            tracing::warn!(error = %e, session = %s.id, "the container of a shell could not be looked up");
        }

        s
    }

    /// Records that a terminal ended, and how.
    pub async fn ended(&self, id: &str, how: &Outcome) {
        if let Err(e) = self.log.end_session(id, self.clock.now(), how).await {
            tracing::error!(error = %e, session = id, "recording the end of a terminal failed");
        }
    }

    /// Commands a node reports, oldest first.
    pub async fn received(&self, node: ServerId, commands: Vec<Reported>) {
        let mut by_session: Vec<(String, Vec<Reported>)> = Vec::new();

        for c in commands {
            match by_session.iter_mut().find(|(s, _)| *s == c.session) {
                Some((_, list)) => list.push(c),
                None => by_session.push((c.session.clone(), vec![c])),
            }
        }

        for (session, list) in by_session {
            if let Err(e) = self.received_from(node, &session, list).await {
                tracing::error!(error = %e, %session, "recording terminal commands failed");
            }
        }
    }

    async fn received_from(&self, node: ServerId, id: &str, commands: Vec<Reported>) -> DomainResult<()> {
        if let Some(mut placed) = self.placing.with(|p| p.get(id).cloned()) {
            // Closed or late: go on with what is known.
            let _ = tokio::time::timeout(PLACE_WAIT, placed.wait_for(|done| *done)).await;
        }

        let session = self.log.get_session(id).await?.filter(|s| s.node.id == node.to_string());

        let Some(session) = session else {
            tracing::warn!(%node, "a node reported commands of a terminal it does not have");
            return Ok(());
        };

        let now = self.clock.now();
        let mut new = Vec::new();

        for c in commands {
            let command = TerminalCommand {
                // Sorts as the node counted them.
                id: format!("{id}-{}-{:012}", cut(c.run, 32), c.seq),
                session_id: id.to_owned(),
                // The node's clock may be off.
                at: Timestamp(c.at.0.min(now.0).max(session.started_at.0)),
                command: cut(c.command, MAX_COMMAND),
                directory: cut(c.directory, 512),
                account: cut(c.account, 64),
                typed: c.typed,
                truncated: c.truncated,
                skipped: c.skipped,
            };

            // Without a command it only says how many are missing at the end
            // of the terminal: nothing an alert rule could match.
            if self.log.add_command(&command).await? && !command.command.is_empty() {
                new.push(command);
            }
        }

        if new.is_empty() {
            return Ok(());
        }

        self.watcher.ran(&session, &new).await
    }

    /// Sessions, newest first.
    pub async fn sessions(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<TerminalSession>> {
        self.log.sessions(f, limit).await
    }

    /// Commands, newest first.
    pub async fn commands(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<CommandRow>> {
        self.log.commands(f, limit).await
    }

    /// Ends the record of terminals that a restart closed (`started`: when
    /// the server started). Then deletes what is too old, once an hour, and
    /// recordings that take too much space, every five minutes.
    pub async fn run(self: Arc<Self>, started: Timestamp, mut shutdown: watch::Receiver<bool>) {
        if let Err(e) = self.log.end_sessions_before(started).await {
            tracing::warn!(error = %e, "ending the record of closed terminals failed");
        }

        if let Err(e) = self.recordings.restarted(started).await {
            tracing::warn!(error = %e, "ending recordings of closed terminals failed");
        }

        let mut tick = tokio::time::interval(SWEEP_EVERY);
        let mut room = tokio::time::interval(ROOM_EVERY);

        loop {
            tokio::select! {
                _ = tick.tick() => self.sweep().await,
                _ = room.tick() => self.make_room().await,
                _ = shutdown.changed() => break,
            }
        }
    }

    async fn make_room(&self) {
        match self.recordings.make_room().await {
            Ok(made) if made.removed == 0 => {}
            Ok(made) => tracing::warn!(
                removed = made.removed,
                bytes = made.bytes,
                max_gb = made.max_gb,
                "recordings deleted before their time: together they took too much space"
            ),
            Err(e) => tracing::warn!(error = %e, "holding recordings to their space failed"),
        }
    }

    async fn sweep(&self) {
        let before = Timestamp(self.clock.now().0 - i64::from(self.keep_days) * DAY_MS);
        match self.log.sweep_commands(before).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(removed = n, "old terminal commands removed"),
            Err(e) => tracing::warn!(error = %e, "removing old terminal commands failed"),
        }

        match self.recordings.sweep().await {
            Ok(0) => {}
            Ok(n) => tracing::info!(removed = n, "old recordings removed"),
            Err(e) => tracing::warn!(error = %e, "removing old recordings failed"),
        }
    }
}
