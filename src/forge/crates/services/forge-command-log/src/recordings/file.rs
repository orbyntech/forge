//! The file of one recording: pieces of text, each packed with zstd and then
//! encrypted, one per line. Files of 0.1.6 hold pieces that are not packed.
//!
//! A piece is bound to its session and its place, so that none can be
//! moved, repeated or taken from another recording.

use std::path::{Path, PathBuf};

use forge_core::{DomainError, DomainResult};
use forge_secrets::Envelope;
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// How hard a piece is packed: 1 to 22.
const LEVEL: i32 = 3;
/// What every zstd frame starts with. Text never does.
const PACKED: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// The text of a piece that was decrypted, so Forge wrote it.
fn unpacked(piece: Vec<u8>) -> DomainResult<Vec<u8>> {
    if piece.starts_with(&PACKED) {
        return zstd::stream::decode_all(piece.as_slice()).map_err(DomainError::internal);
    }

    Ok(piece)
}

fn aad(session: &str, part: u32) -> String {
    format!("terminal-recording:{session}:{part}")
}

/// A session id is hex: nothing else becomes a file name.
pub(super) fn path(folder: &Path, session: &str) -> DomainResult<PathBuf> {
    if session.is_empty() || session.len() > 64 || !session.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(DomainError::Invalid("not a session".into()));
    }

    Ok(folder.join(format!("{session}.rec")))
}

/// Writes pieces to a new file.
#[derive(Debug)]
pub(super) struct Writer {
    file: File,
    session: String,
    envelope: Envelope,
    pub(super) parts: u32,
}

impl Writer {
    pub(super) async fn create(folder: &Path, session: &str, envelope: Envelope) -> DomainResult<Self> {
        let path = path(folder, session)?;
        tokio::fs::create_dir_all(folder).await.map_err(DomainError::internal)?;
        let mut open = OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        open.mode(0o600);
        let file = open.open(path).await.map_err(DomainError::internal)?;

        Ok(Self { file, session: session.to_owned(), envelope, parts: 0 })
    }

    pub(super) async fn write(&mut self, text: &str) -> DomainResult<()> {
        let packed = zstd::bulk::compress(text.as_bytes(), LEVEL).map_err(DomainError::internal)?;
        let mut sealed = self.envelope.seal(&packed, &aad(&self.session, self.parts)).map_err(DomainError::internal)?;
        sealed.push('\n');
        self.file.write_all(sealed.as_bytes()).await.map_err(DomainError::internal)?;
        self.file.flush().await.map_err(DomainError::internal)?;
        self.parts += 1;

        Ok(())
    }
}

/// Everything in a file. `parts`: how many it must have, once that is known.
pub(super) async fn read(
    folder: &Path,
    session: &str,
    envelope: &Envelope,
    parts: Option<u32>,
) -> DomainResult<String> {
    let gone = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => DomainError::NotFound("recording".into()),
        _ => DomainError::internal(e),
    };

    let file = File::open(path(folder, session)?).await.map_err(gone)?;
    let mut lines = BufReader::new(file).lines();
    let (mut text, mut seen) = (String::new(), 0);

    while let Some(line) = lines.next_line().await.map_err(DomainError::internal)? {
        let piece = envelope.open(&line, &aad(session, seen));

        let Ok(piece) = piece else {
            // The last piece of a session that goes on, or that a crash cut.
            if parts.is_none() {
                break;
            }

            return Err(DomainError::Conflict("the file of this recording was changed".into()));
        };

        text.push_str(&String::from_utf8_lossy(&unpacked(piece)?));
        seen += 1;
    }

    if parts.is_some_and(|p| p != seen) {
        return Err(DomainError::Conflict("the file of this recording is not complete".into()));
    }

    Ok(text)
}
