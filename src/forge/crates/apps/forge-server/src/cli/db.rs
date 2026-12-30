//! `forge-server db` subcommands.

use forge_server::ServerConfig;

use super::args::*;

const MIB: u64 = 1024 * 1024;

/// Fails when a command or flag of this binary is missing from its reference
/// page (`docs/src/content/docs/reference/cli/forge-server.md`): every subcommand has a
/// `## forge-server <path>` (or `### …`) heading and every flag and argument appears.
pub(crate) async fn db_command(config: &ServerConfig, cmd: DbCmd) -> anyhow::Result<()> {
    use forge_store::provision::{self, Contents};

    match cmd {
        DbCmd::Show => {
            println!("operational: {}", config.database_display());
            println!("analytics:   engine={:?} database={}", config.analytics.engine, config.analytics_name());

            if let Some(u) = config.analytics_url() {
                println!("             {}", forge_server::config::redact_url(&u));
            }
        }
        DbCmd::Compact => {
            use forge_core::datastore::DataStore;

            let url = config.database_url();
            anyhow::ensure!(url.starts_with("sqlite:"), "PostgreSQL reuses the room of deleted data by itself");
            anyhow::ensure!(
                provision::check(&url).await?.contents == Contents::Forge,
                "{} is not a database of this Forge version",
                config.database_display()
            );

            let store = forge_store::Store::connect(&url).await?;
            let before = store.facts().await?.size_bytes;
            store.compact().await.map_err(|e| anyhow::anyhow!("is Forge stopped? {e}"))?;
            let after = store.facts().await?.size_bytes;
            println!("compacted: {} MiB -> {} MiB", before.div_ceil(MIB), after.div_ceil(MIB));
        }
        DbCmd::Check { create, allow_shared, json } => {
            let url = config.database_url();
            let mut report = provision::check(&url)
                .await
                .map_err(|e| anyhow::anyhow!("cannot reach {}: {e}", config.database_display()))?;
            let mut created = false;

            if create && report.contents == Contents::Missing && report.can_create != Some(false) {
                created = provision::create_if_missing(&url)
                    .await
                    .map_err(|e| anyhow::anyhow!("creating the database: {e}"))?;
                report = provision::check(&url).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            }

            let usable = report.usable(allow_shared);

            if json {
                println!("{}", serde_json::json!({ "report": report, "created": created, "usable": usable }));
            } else {
                println!("database: {}", config.database_display());

                if let Some(v) = &report.server_version {
                    println!("server:   {v}");
                }

                let what = match report.contents {
                    Contents::Missing if report.can_create == Some(false) => format!(
                        "missing, and this role may not create databases. Ask an administrator to run: CREATE DATABASE {} OWNER <role>;",
                        config.database_name()
                    ),
                    Contents::Missing => "missing; `--create` (or the first start) creates it".into(),
                    Contents::Empty => "empty; Forge will create its tables".into(),
                    Contents::Forge => {
                        format!("Forge database with {} tables; migrations bring it up to date", report.tables)
                    }
                    Contents::ForgeNewer => "Forge tables from a newer Forge build; upgrade this server first".into(),
                    Contents::Foreign => format!(
                        "{} tables that are not Forge's; pass --allow-shared to put Forge's tables next to them",
                        report.tables
                    ),
                };

                if created {
                    println!("created:  {}", config.database_name());
                }

                println!("contents: {what}");
                println!("usable:   {}", if usable { "yes" } else { "no" });
            }

            if !usable {
                std::process::exit(4);
            }
        }
    }

    Ok(())
}
