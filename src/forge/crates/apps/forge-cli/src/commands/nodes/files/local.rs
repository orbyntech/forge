//! Writing downloads to local files.

use std::io::Write as _;

use crate::error::{CliError, Exit, Result};

/// Streams a GET response into `local` through a `.forge-part` file.
pub(super) async fn save_to(resp: &mut reqwest::Response, local: &std::path::Path) -> Result<u64> {
    let tmp = local.with_extension("forge-part");
    let mut f = std::fs::File::create(&tmp)?;
    let mut n = 0u64;
    let res: Result<()> = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))? {
            f.write_all(&chunk)?;
            n += chunk.len() as u64;
        }

        f.sync_all()?;
        Ok(())
    }
    .await;
    drop(f);

    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    std::fs::rename(&tmp, local)?;

    Ok(n)
}

pub(super) fn refuse_existing(local: &std::path::Path, force: bool) -> Result<()> {
    if local.exists() && !force {
        return Err(CliError::new(Exit::Conflict, format!("{} exists; use --force to replace it", local.display())));
    }

    Ok(())
}
