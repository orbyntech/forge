//! SFTP error replies and their mapping from file-service errors.

use forge_files::FileError;
use russh_sftp::protocol::StatusCode;
use russh_sftp::server::StatusReply;

/// An SFTP error reply.
#[derive(Debug)]
pub struct SftpError(StatusReply);

impl From<SftpError> for StatusReply {
    fn from(e: SftpError) -> Self {
        e.0
    }
}

pub(super) fn err(code: StatusCode, msg: impl Into<String>) -> SftpError {
    SftpError(code.with_message(msg))
}

impl From<FileError> for SftpError {
    fn from(e: FileError) -> Self {
        let code = match e {
            FileError::NotFound(_) => StatusCode::NoSuchFile,
            FileError::Denied(_) | FileError::StepUp(_) => StatusCode::PermissionDenied,
            FileError::Unavailable(_) => StatusCode::NoConnection,
            _ => StatusCode::Failure,
        };

        err(code, e.to_string())
    }
}

pub(super) type R<T> = Result<T, SftpError>;
