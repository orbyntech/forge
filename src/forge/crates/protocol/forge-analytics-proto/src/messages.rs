//! The control messages between forge-server and the analytics worker.
//!
//! The first frame on every connection is [`Request::Hello`]; the worker
//! closes a connection whose secret is wrong or whose protocol differs.
//! Each request gets exactly one [`Response`], except [`Request::ExportLogs`],
//! which gets one per chunk. Requests on one connection are answered in
//! order; forge-server keeps a small pool of connections.

use forge_core::analytics::{AnalyticsMaps, ContainerHistory, Histogram, NodeHistory, NodeReport};
use forge_core::log_filter::{ValueCounts, ValueSource};
use forge_core::logs::{LogEvent, LogQuery};
use forge_core::{ServerId, ServiceId, Timestamp};
use serde::{Deserialize, Serialize};

use crate::tuning::{Setting, Tuning};
use crate::views::{SettingResult, WorkerReport};

/// Version of this protocol; a worker built for another answers
/// [`WorkerError::ProtocolMismatch`].
pub const PROTOCOL: u32 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "args", rename_all = "snake_case")]
pub enum Request {
    /// Authenticates the connection with the secret the server handed the
    /// worker on stdin.
    Hello {
        secret: String,
        protocol: u32,
    },
    /// Liveness: answered from the connection task, never queued.
    Ping,
    /// Replaces the control-plane maps.
    PushMaps(AnalyticsMaps),
    /// The effective settings changed.
    SetTuning(Tuning),
    /// Status, usage and the ingest queue.
    Report,
    /// Applies `settings` from `tuning` to the engine and reports each one.
    Apply {
        settings: Vec<Setting>,
        tuning: Tuning,
    },
    /// Restarts the managed engine now.
    RestartEngine,
    /// A new certificate and key for the agent upload listener (D-145): new
    /// connections use it at once, open ones keep theirs. forge-server sends
    /// it before the current one expires, so a long-running worker never
    /// serves an expired certificate.
    SetAgentTls(crate::config::AgentTls),
    /// An app's log body for `service` (Seq/CLEF, OTLP JSON or NDJSON, as
    /// `fmt` says); the body is the frame's blob.
    IngestLogs {
        service: ServiceId,
        now: Timestamp,
        /// Absent from older servers: Seq/CLEF.
        #[serde(default)]
        fmt: forge_core::spool::BodyFormat,
    },
    /// One heartbeat's telemetry. The blob holds an encoded `NodeMetrics`
    /// (`metrics_len` bytes, possibly 0) followed by an encoded
    /// `ContainerLogBatch` (the rest, possibly empty).
    Telemetry {
        server: ServerId,
        now: Timestamp,
        metrics_len: u32,
    },
    NodeHistory {
        server: ServerId,
        from: i64,
        to: i64,
    },
    NodeReport {
        server: ServerId,
        from: i64,
        to: i64,
    },
    ContainerHistory {
        server: ServerId,
        container: Option<String>,
        from: i64,
        to: i64,
        limit: u32,
    },
    QueryLogs {
        query: LogQuery,
        now: Timestamp,
    },
    LogHistogram {
        query: LogQuery,
        now: Timestamp,
    },
    /// The most frequent values of a name (D-348).
    LogValues {
        query: LogQuery,
        now: Timestamp,
        sources: Vec<ValueSource>,
        limit: u32,
    },
    /// Deletes stored log events (issue #93); answered with [`Reply::Purged`].
    PurgeLogs(forge_core::analytics::LogPurge),
    /// Sizes and row counts of the store (D-297).
    Storage,
    /// Log events and their size per service (D-297).
    LogServices,
    /// One administrator statement (D-297).
    RunSql(forge_core::analytics_sql::SqlRequest),
    /// Stored log events as a file (D-297): answered with
    /// [`Reply::ExportChunk`] frames, whose blobs make up the file, and a
    /// final [`Reply::ExportEnd`]. An error frame at any point ends it.
    ExportLogs(forge_core::analytics_sql::LogExport),
    /// The ingest keys used on nodes since the last such request (D-351).
    TakeKeyUses,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Reply {
    Ok,
    Pong {
        pid: u32,
    },
    Report(Box<WorkerReport>),
    Applied(Vec<SettingResult>),
    Ingested {
        count: usize,
    },
    /// The container batch `seq` to acknowledge (0: none stored).
    TelemetryAck {
        ack: u64,
    },
    NodeHistory(NodeHistory),
    NodeReport(Box<NodeReport>),
    ContainerHistory(ContainerHistory),
    Logs(Vec<LogEvent>),
    Histogram(Histogram),
    Values(ValueCounts),
    /// Log events a [`Request::PurgeLogs`] deleted.
    Purged {
        rows: u64,
    },
    Storage(forge_core::analytics_sql::StorageStats),
    LogServices(Vec<forge_core::analytics_sql::ServiceLogs>),
    Sql(forge_core::analytics_sql::SqlOutcome),
    /// The next bytes of an export, in the frame's blob.
    ExportChunk,
    /// The export is complete.
    ExportEnd,
    KeyUses(Vec<forge_core::analytics::KeyUse>),
}

/// Why the worker refused a request. A closed set of codes; free text only
/// where it carries the engine's own reason or a validation message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum WorkerError {
    #[error("analytics is off")]
    Off,
    #[error("analytics is unavailable: {reason}")]
    Unavailable { reason: String },
    #[error("log ingest is busy; retry shortly")]
    Busy,
    #[error("the analytics database is low on disk space")]
    DiskLow,
    #[error("too many log searches or exports are running; retry shortly")]
    SearchBusy,
    #[error("{reason}")]
    Invalid { reason: String },
    #[error("{reason}")]
    BadBody { reason: String },
    #[error("the analytics engine is not run by Forge")]
    NotManaged,
    #[error("the connection is not authenticated")]
    Unauthorized,
    #[error("protocol {got} is not supported; this worker speaks {expected}")]
    ProtocolMismatch { expected: u32, got: u32 },
    #[error("unexpected message: {reason}")]
    Protocol { reason: String },
    #[error("the analytics worker is stopping")]
    Stopped,
}

/// One answer.
pub type Response = Result<Reply, WorkerError>;

impl From<forge_core::analytics::AnalyticsError> for WorkerError {
    fn from(e: forge_core::analytics::AnalyticsError) -> Self {
        use forge_core::analytics::AnalyticsError as A;

        match e {
            A::Off => WorkerError::Off,
            A::WorkerDown | A::WorkerMissing(_) => WorkerError::Stopped,
            A::Unavailable(reason) => WorkerError::Unavailable { reason },
            A::Busy => WorkerError::Busy,
            A::DiskLow => WorkerError::DiskLow,
            A::SearchBusy => WorkerError::SearchBusy,
            A::Invalid(reason) => WorkerError::Invalid { reason },
            A::BadBody(reason) => WorkerError::BadBody { reason },
        }
    }
}

impl From<WorkerError> for forge_core::analytics::AnalyticsError {
    fn from(e: WorkerError) -> Self {
        use forge_core::analytics::AnalyticsError as A;

        match e {
            WorkerError::Off => A::Off,
            WorkerError::Unavailable { reason } => A::Unavailable(reason),
            WorkerError::Busy => A::Busy,
            WorkerError::DiskLow => A::DiskLow,
            WorkerError::SearchBusy => A::SearchBusy,
            WorkerError::Invalid { reason } => A::Invalid(reason),
            WorkerError::BadBody { reason } => A::BadBody(reason),
            WorkerError::NotManaged => A::Invalid("the analytics engine is not run by Forge".into()),
            WorkerError::Unauthorized
            | WorkerError::ProtocolMismatch { .. }
            | WorkerError::Protocol { .. }
            | WorkerError::Stopped => A::WorkerDown,
        }
    }
}
