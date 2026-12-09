//! The record set for forge-dns and a stack's name rows.

use super::*;

/// Why the server's `names.json` could not be written.
#[derive(Debug, thiserror::Error)]
enum WriteError {
    #[error("{0}")]
    Encode(#[from] serde_json::Error),
    #[error("{path}: {source}")]
    Io { path: String, source: std::io::Error },
}

/// `path` with an I/O error, as the log shows it.
fn io(path: &std::path::Path) -> impl Fn(std::io::Error) -> WriteError + '_ {
    move |source| WriteError::Io { path: path.display().to_string(), source }
}

/// Writes `merged` to `path` through a temporary file.
fn write_records(path: &std::path::Path, merged: &Records) -> Result<(), WriteError> {
    let text = serde_json::to_vec_pretty(merged)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(io(&tmp))?;

    // The server's umask is 0077; forge-dns is another user
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).map_err(io(&tmp))?;
    }

    std::fs::rename(&tmp, path).map_err(io(path))
}

impl Names {
    /// One record set for the server host's forge-dns: every cluster of
    /// every workspace (D-175), written atomically to `path`
    /// (`[dns] records_file`, world-readable, 0644, so forge-dns running as
    /// its own user can read it). A failure is logged; the next pass retries.
    pub(super) async fn write_server_records(&self, path: std::path::PathBuf, sets: Vec<Records>) {
        let merged = merge_records(sets, self.ports.clock.now().0);
        let r = tokio::task::spawn_blocking(move || write_records(&path, &merged)).await;

        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!(error = %e, "writing the server's names.json failed"),
            Err(e) => tracing::warn!(error = %e, "writing the server's names.json failed"),
        }
    }
}

/// A compose stack's environment and the `app` value of its name rows
/// (`<environment label>/<stack>`); `None` when the stack does not exist.
pub async fn stack_app(
    stacks: &dyn forge_core::stacks::StackRepository,
    tenancy: &dyn forge_core::ports::TenancyRepository,
    id: forge_core::StackId,
) -> forge_core::DomainResult<Option<(forge_core::EnvironmentId, String)>> {
    let Some(s) = stacks.get_stack(id).await? else { return Ok(None) };
    let env = tenancy.get_environment(s.environment_id).await?;
    let label = forge_catalog::names::label_from(&env.name).unwrap_or_default();

    Ok(Some((s.environment_id, format!("{label}/{}", s.name))))
}

/// Several clusters' record sets as one.
#[must_use]
pub fn merge_records(sets: Vec<Records>, now_ms: i64) -> Records {
    let mut zones: Vec<String> = Vec::new();
    let mut records = Vec::new();

    for s in sets {
        zones.extend(s.zones);
        records.extend(s.records);
    }

    zones.sort();
    zones.dedup();
    records.sort();
    records.dedup();

    Records {
        version: forge_catalog::names::RECORDS_VERSION,
        generated_at_ms: now_ms,
        zones,
        ttl: forge_catalog::names::RECORDS_TTL,
        records,
    }
}
