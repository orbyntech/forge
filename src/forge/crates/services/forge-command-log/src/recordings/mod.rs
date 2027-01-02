//! Recordings of what shells showed (D-337).
//!
//! Output and size changes become an asciicast, written in encrypted pieces
//! while the shell runs. What is typed is never recorded: a password at a
//! hidden prompt would be in it. The shell never waits for the disk; a
//! recording that cannot keep up ends, and the person is told.

mod cast;
mod file;
mod room;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use forge_core::ports::{AuditRecorder, SettingsRepository};
use forge_core::remote::TermSize;
use forge_core::remote_requests::{RemoteAlarm, RemoteAlarms};
use forge_core::terminal_recordings::{
    RECORDING_SETTING, RecordWhere, RecordingCut, RecordingPolicy, RecordingRepository, TerminalRecording,
};
use forge_core::{Clock, DomainError, DomainResult, ServerId, Timestamp, WorkspaceId};
use forge_secrets::Envelope;
use tokio::sync::mpsc;

/// Text collected before it is written.
const PIECE: usize = 64 * 1024;
/// How long text waits for more before it is written.
const FLUSH: Duration = Duration::from_secs(3);
/// Reads that may wait for the disk.
const WAITING: usize = 512;
const DAY: Duration = Duration::from_secs(86_400);

/// What to record.
#[derive(Debug, Clone)]
pub struct NewRecording {
    pub session: String,
    pub workspace_id: WorkspaceId,
    pub server_id: ServerId,
    pub size: TermSize,
    /// The most output it keeps.
    pub most: u64,
}

/// Keeps recordings: files in a folder, and what is known about them.
#[derive(Debug, Clone)]
pub struct Recordings {
    pub folder: PathBuf,
    pub envelope: Envelope,
    pub known: Arc<dyn RecordingRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub alarms: Arc<dyn RemoteAlarms>,
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
}

#[derive(Debug)]
enum Event {
    Output(Timestamp, Vec<u8>),
    Resize(Timestamp, TermSize),
}

/// A recording while its shell runs. Dropping it ends the recording.
#[derive(Debug)]
pub struct Tape {
    events: Option<mpsc::Sender<Event>>,
    clock: Arc<dyn Clock>,
    left: u64,
    cut: Arc<std::sync::OnceLock<RecordingCut>>,
}

impl Tape {
    /// Records output. `Some`: the recording just ended, and why.
    pub fn output(&mut self, data: &[u8]) -> Option<RecordingCut> {
        let fits = usize::try_from(self.left).unwrap_or(usize::MAX).min(data.len());
        let ended = self.send(Event::Output(self.clock.now(), data[..fits].to_vec()));
        self.left -= fits as u64;

        if ended.is_none() && fits < data.len() {
            return self.end(RecordingCut::TooLarge);
        }

        ended
    }

    pub fn resized(&mut self, size: TermSize) {
        self.send(Event::Resize(self.clock.now(), size));
    }

    fn send(&mut self, event: Event) -> Option<RecordingCut> {
        let events = self.events.as_ref()?;

        // Full or closed: the disk is too slow, or writing failed.
        if events.try_send(event).is_ok() { None } else { self.end(RecordingCut::Failed) }
    }

    fn end(&mut self, why: RecordingCut) -> Option<RecordingCut> {
        self.events.take()?;
        let _ = self.cut.set(why);

        Some(why)
    }
}

/// Writes what comes in until the shell ends.
struct Writing {
    file: file::Writer,
    text: cast::Text,
    started: Timestamp,
    /// Text that is not written yet.
    piece: String,
    bytes: u64,
}

impl Writing {
    fn take(&mut self, event: Event) {
        match event {
            Event::Output(at, data) => {
                self.bytes += data.len() as u64;
                self.piece.push_str(&self.text.output(at.0 - self.started.0, &data));
            }
            Event::Resize(at, size) => self.piece.push_str(&cast::resize(at.0 - self.started.0, size)),
        }
    }

    async fn flush(&mut self) -> DomainResult<()> {
        if self.piece.is_empty() {
            return Ok(());
        }

        self.file.write(&self.piece).await?;
        self.piece.clear();

        Ok(())
    }

    async fn run(&mut self, mut events: mpsc::Receiver<Event>) -> DomainResult<()> {
        let mut tick = tokio::time::interval(FLUSH);

        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => {
                        self.take(event);

                        if self.piece.len() >= PIECE {
                            self.flush().await?;
                        }
                    }
                    None => return self.flush().await,
                },
                _ = tick.tick() => self.flush().await?,
            }
        }
    }
}

impl Recordings {
    pub async fn policy(&self) -> DomainResult<RecordingPolicy> {
        let stored = self.settings.get_setting(RECORDING_SETTING).await?;

        stored
            .map_or_else(|| Ok(RecordingPolicy::default()), |s| serde_json::from_str(&s).map_err(DomainError::internal))
    }

    pub async fn set_policy(&self, policy: RecordingPolicy) -> DomainResult<()> {
        let text = serde_json::to_string(&policy.check()?).map_err(DomainError::internal)?;

        self.settings.put_setting(RECORDING_SETTING, &text, self.clock.now()).await
    }

    /// Whether a shell is recorded there.
    #[must_use]
    pub const fn wanted(policy: RecordingPolicy, protected: bool) -> bool {
        match policy.record {
            RecordWhere::Nowhere => false,
            RecordWhere::Protected => protected,
            RecordWhere::Everywhere => true,
        }
    }

    /// Starts a recording. The file is there, with its header, before this
    /// returns.
    pub async fn start(&self, new: NewRecording) -> DomainResult<Tape> {
        let started = self.clock.now();
        let keep = DAY * self.policy().await?.keep_days;
        let mut file = file::Writer::create(&self.folder, &new.session, self.envelope.clone()).await?;
        file.write(&cast::header(new.size, started.0)).await?;
        self.known
            .add_recording(&TerminalRecording {
                session: new.session.clone(),
                workspace_id: new.workspace_id,
                server_id: new.server_id,
                started_at: started,
                ended_at: None,
                bytes: 0,
                parts: 0,
                cut: None,
                expires_at: started.plus(keep),
            })
            .await?;

        let (tx, rx) = mpsc::channel(WAITING);
        let cut = Arc::new(std::sync::OnceLock::new());
        let tape = Tape { events: Some(tx), clock: self.clock.clone(), left: new.most, cut: cut.clone() };
        let me = self.clone();

        tokio::spawn(async move {
            let mut w = Writing { file, text: cast::Text::default(), started, piece: String::new(), bytes: 0 };
            let failed = w.run(rx).await.inspect_err(|e| {
                tracing::error!(error = %e, session = %new.session, "recording a terminal failed");
            });
            let cut = failed.err().map(|_| RecordingCut::Failed).or_else(|| cut.get().copied());
            let size = (w.bytes, w.file.parts);

            if let Err(e) = me.known.end_recording(&new.session, me.clock.now(), size, cut).await {
                tracing::error!(error = %e, session = %new.session, "the end of a recording was not noted");
            }
        });

        Ok(tape)
    }

    /// Tells people about a session that should be recorded and is not.
    pub async fn missed(&self, alarm: &RemoteAlarm) {
        if let Err(e) = self.alarms.raise(alarm).await {
            tracing::error!(error = %e, session = %alarm.key, "an alarm about a recording was not raised");
        }
    }

    /// Those of these sessions that have one.
    pub async fn of(&self, sessions: &[String]) -> DomainResult<Vec<TerminalRecording>> {
        self.known.recordings(sessions).await
    }

    /// The recording as an asciicast. One of a shell that still runs goes as
    /// far as it was written.
    pub async fn read(&self, session: &str) -> DomainResult<(TerminalRecording, String)> {
        let found = self.of(&[session.to_owned()]).await?.pop();
        let known = found.ok_or_else(|| DomainError::NotFound("recording".into()))?;

        // A crash can lose the number of pieces, but not what was written.
        let sure = known.ended_at.is_some() && known.cut != Some(RecordingCut::ServerStopped);
        let text = file::read(&self.folder, session, &self.envelope, sure.then_some(known.parts)).await?;

        Ok((known, text))
    }

    /// Ends those that a restart left open.
    pub async fn restarted(&self, started: Timestamp) -> DomainResult<()> {
        self.known.end_open_recordings(started).await
    }

    /// Deletes those whose time passed: the file first, so that none is left
    /// that nobody knows about.
    pub async fn sweep(&self) -> DomainResult<usize> {
        let old = self.known.expired_recordings(self.clock.now()).await?;

        for session in &old {
            self.remove(session).await?;
        }

        Ok(old.len())
    }

    async fn remove(&self, session: &str) -> DomainResult<()> {
        match tokio::fs::remove_file(file::path(&self.folder, session)?).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(DomainError::internal(e)),
        }

        self.known.remove_recording(session).await
    }
}
