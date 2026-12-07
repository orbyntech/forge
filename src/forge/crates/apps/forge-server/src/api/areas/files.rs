//! The file explorer's state: browsing and changing files on nodes,
//! uploads, search, trash and the SFTP gateway's grants.

use std::net::SocketAddr;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

use axum::extract::FromRef;

use crate::platform::Platform;
use crate::state::AppState;

/// What the file handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct FilesState(Arc<FilesArea>);

/// The file explorer area. Dereferences to the shared [`Platform`]; the
/// rules already live in `forge-files`.
#[derive(Debug)]
pub struct FilesArea {
    pub platform: Arc<Platform>,
    /// File explorer: roots, authorization, uploads and audit (API and SFTP).
    pub files: Arc<forge_files::FileService>,
    /// SFTP gateway host key (`None` when the gateway is disabled).
    pub sftp_host_key: Option<Arc<forge_file_gateway::HostKey>>,
    /// Address the SFTP gateway actually listens on (set at start).
    pub sftp_bound: OnceLock<SocketAddr>,
}

impl FilesState {
    /// Wraps the area.
    pub fn new(area: FilesArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for FilesState {
    type Target = FilesArea;

    fn deref(&self) -> &FilesArea {
        &self.0
    }
}

impl Deref for FilesArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for FilesState {
    fn from_ref(state: &AppState) -> Self {
        state.files_area.clone()
    }
}
