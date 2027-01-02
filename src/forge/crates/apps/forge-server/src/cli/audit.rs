//! `forge-server audit` subcommands: recovery of the audit log's key and
//! checkpoints on the server host (D-303).

use anyhow::Context as _;
use forge_audit::{AuditSigner, CheckpointFiles, CheckpointView};
use forge_core::audit_actions;
use forge_core::ports::AuditRepository;
use forge_server::{ServerConfig, Services};
use serde::Serialize;

use super::args::*;

/// Audit details of [`accept`].
#[derive(Serialize)]
struct Accepted {
    /// What verification said before.
    checkpoint: Option<CheckpointView>,
    first_invalid: Option<(i64, String)>,
    checkpoint_error: Option<String>,
    via: &'static str,
}

/// Audit details of [`new_key`].
#[derive(Serialize)]
struct NewKey {
    unverifiable_up_to: i64,
    via: &'static str,
}

pub(crate) async fn audit_command(config: ServerConfig, cmd: AuditCmd) -> anyhow::Result<()> {
    match cmd {
        AuditCmd::Accept => accept(config).await,
        AuditCmd::NewKey => new_key(config).await,
    }
}

async fn accept(config: ServerConfig) -> anyhow::Result<()> {
    writable(&config).await?;
    let state = Services::build(config).await?;
    let before = state.audit.verify().await?;
    state
        .audit_system(
            audit_actions::AUDIT_CHECKPOINT_ACCEPT,
            serde_json::to_value(Accepted {
                checkpoint: before.checkpoint,
                first_invalid: before.first_invalid,
                checkpoint_error: before.checkpoint_error,
                via: "forge-server audit accept",
            })?,
        )
        .await;
    state.audit.restart_checkpoints().await.context("writing the checkpoint; run the command again")?;
    println!("Accepted the audit log as it is now. Earlier checkpoints stay in the files but no longer count.");

    Ok(())
}

/// Refuses before anything is changed when a checkpoint file, such as one on
/// a share that is not mounted, cannot be written.
async fn writable(config: &ServerConfig) -> anyhow::Result<()> {
    let files = CheckpointFiles::new(&config.data_dir, config.audit.checkpoint_dir.as_deref());
    tokio::task::spawn_blocking(move || files.writable()).await??;

    Ok(())
}

/// Makes the key without the services: they refuse to start without one.
async fn new_key(config: ServerConfig) -> anyhow::Result<()> {
    let path = config.audit_key_path();

    if path.exists() {
        anyhow::bail!("{} exists; nothing to do", path.display());
    }

    writable(&config).await?;
    let store = forge_store::Store::connect(&config.database_url()).await.context("opening the database")?;
    let last = store.last_entry().await?.map_or(0, |e| e.seq);
    drop(store);

    let at = path.clone();
    tokio::task::spawn_blocking(move || AuditSigner::create(&at)).await??;
    let state = Services::build(config).await?;
    state
        .audit_system(
            audit_actions::AUDIT_KEY_NEW,
            serde_json::to_value(NewKey { unverifiable_up_to: last, via: "forge-server audit new-key" })?,
        )
        .await;
    state.audit.restart_checkpoints().await.context("writing the checkpoint; run `forge-server audit accept`")?;
    println!("Made a new audit key in {}. Entries 1 to {last} can no longer be verified.", path.display());

    Ok(())
}
