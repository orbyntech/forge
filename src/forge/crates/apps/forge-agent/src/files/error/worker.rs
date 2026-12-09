//! [`AppWorkerError`]: the conditions of an app root's file worker
//! (`app_worker.rs`, Linux), as the agent reported them before the feature
//! had its own type.

use std::io;

use crate::error::AgentError;

/// A refused or failed operation on an app's folder, in the helper that
/// starts the worker or in the worker itself.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AppWorkerError {
    /// Owners in an app's folder stay the app's account's.
    #[error("files in an app's folder belong to the app's account; changing the owner is not allowed")]
    OwnerChange,
    /// The `.forge` launcher folder is Forge's.
    #[error("`.forge` holds the app's launcher, which Forge manages; it cannot be changed here")]
    Launcher,
    /// The app's folder itself is never moved or removed.
    #[error("the app's folder itself cannot be moved or removed here")]
    AppFolderItself,
    /// The operation's root is no app root.
    #[error("not an app root")]
    NotAnAppRoot,
    /// The request is over the input cap.
    #[error("the request is too large")]
    RequestTooLarge,
    /// The worker slots are closed.
    #[error("the file service is shutting down")]
    ShuttingDown,
    /// The helper's own path is unknown.
    #[error("cannot find the helper binary: {0}")]
    NoHelperBinary(io::Error),
    /// The worker did not start.
    #[error("cannot start the file worker: {0}")]
    WorkerStart(io::Error),
    /// The worker's stdin was not piped.
    #[error("no worker input")]
    NoInput,
    /// The worker's stdout was not piped.
    #[error("no worker output")]
    NoOutput,
    /// The worker's answer is over the output cap.
    #[error("the file worker's answer is too large")]
    AnswerTooLarge,
    /// The worker ran past its time limit.
    #[error("the operation did not finish within {secs} s")]
    TimedOut { secs: u64 },
    /// The worker's answer does not parse or is incomplete.
    #[error("the file worker sent an invalid answer")]
    InvalidAnswer,
    /// The worker's own error text, cut to 2,000 characters.
    #[error("{0}")]
    Worker(String),
    /// The worker's arguments are not four.
    #[error("usage: file-worker <uid> <gid> <base> <store>")]
    Usage,
    /// The uid argument is no number.
    #[error("bad uid")]
    BadUid,
    /// The gid argument is no number.
    #[error("bad gid")]
    BadGid,
    /// The base argument is no valid path.
    #[error("{0}")]
    BadBase(String),
    /// The request on stdin does not parse.
    #[error("invalid request: {0}")]
    InvalidRequest(serde_json::Error),
    /// The request is not the one the helper prepares.
    #[error("refused: not the app's folder")]
    NotTheAppsFolder,
    /// The worker runs as root.
    #[error("refused: a worker never runs as root")]
    AsRoot,
    /// An id of the worker is not the app's.
    #[error("refused: the worker does not run as the app's account")]
    WrongAccount,
    /// The worker holds another group.
    #[error("refused: the worker holds other groups")]
    OtherGroups,
}

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<AppWorkerError> for AgentError {
    fn from(e: AppWorkerError) -> Self {
        use AppWorkerError as W;

        let text = e.to_string();

        match e {
            W::OwnerChange
            | W::Launcher
            | W::AppFolderItself
            | W::NotTheAppsFolder
            | W::AsRoot
            | W::WrongAccount
            | W::OtherGroups => Self::Denied(text),
            W::BadBase(_) => Self::Invalid(text),
            W::NotAnAppRoot
            | W::RequestTooLarge
            | W::ShuttingDown
            | W::NoHelperBinary(_)
            | W::WorkerStart(_)
            | W::NoInput
            | W::NoOutput
            | W::AnswerTooLarge
            | W::TimedOut { .. }
            | W::InvalidAnswer
            | W::Worker(_)
            | W::Usage
            | W::BadUid
            | W::BadGid
            | W::InvalidRequest(_) => Self::Failed(text),
        }
    }
}
