use async_trait::async_trait;
use forge_core::model::Site;
use forge_core::ports::SiteRepository;
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn site_row(r: &AnyRow) -> DomainResult<Site> {
    Ok(Site {
        id: text(r, "id")?,
        workspace_id: parsed(r, "workspace_id")?,
        name: text(r, "name")?,
        config: json(r, "config")?,
        edge_status: json(r, "edge_status")?,
        created_at: ts(r, "created_at")?,
        updated_at: ts(r, "updated_at")?,
    })
}

/// The normalized, distinct domains a site config lists.
fn site_domains(config: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = config["spec"]["domains"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(model::domain_key)
        .filter(|d| !d.is_empty())
        .collect();
    out.sort();
    out.dedup();

    out
}

const UPSERT_SITE: &str = "INSERT INTO sites (id, workspace_id, name, config, edge_status, created_at, updated_at)
     VALUES ($1, $2, $3, $4, $5, $6, $7)
     ON CONFLICT (id) DO UPDATE SET config = $4, edge_status = $5, updated_at = $7";

/// Claims `domain` for `site` in `ws` inside `tx`; `Some(owner)` when
/// another site holds it.
async fn claim_domain(
    tx: &mut sqlx::Transaction<'_, sqlx::Any>,
    ws: &str,
    domain: &str,
    site: &str,
) -> DomainResult<Option<String>> {
    let inserted = sqlx::query(
        "INSERT INTO site_domains (workspace_id, domain, site_id) VALUES ($1, $2, $3)
         ON CONFLICT (workspace_id, domain) DO NOTHING",
    )
    .bind(ws)
    .bind(domain)
    .bind(site)
    .execute(&mut **tx)
    .await
    .map_err(db_err)?
    .rows_affected();

    // Claimed: the usual case costs one indexed insert.
    if inserted > 0 {
        return Ok(None);
    }

    let owner: String = sqlx::query_scalar("SELECT site_id FROM site_domains WHERE workspace_id = $1 AND domain = $2")
        .bind(ws)
        .bind(domain)
        .fetch_one(&mut **tx)
        .await
        .map_err(db_err)?;

    Ok((owner != site).then_some(owner))
}

impl Store {
    /// The sites of one workspace, by name.
    pub async fn list_workspace_sites(&self, ws: WorkspaceId) -> DomainResult<Vec<Site>> {
        let rows = sqlx::query("SELECT * FROM sites WHERE workspace_id = $1 ORDER BY name")
            .bind(ws.to_string())
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        rows.iter().map(site_row).collect()
    }
}

#[async_trait]
impl SiteRepository for Store {
    async fn put_site(&self, s: &Site) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO sites (id, workspace_id, name, config, edge_status, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (id) DO UPDATE SET config = $4, edge_status = $5, updated_at = $7",
        )
        .bind(&s.id)
        .bind(s.workspace_id.to_string())
        .bind(&s.name)
        .bind(s.config.to_string())
        .bind(s.edge_status.to_string())
        .bind(s.created_at.0)
        .bind(s.updated_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn save_site_claiming(&self, s: &Site) -> DomainResult<Result<(), model::DomainTaken>> {
        let ws = s.workspace_id.to_string();
        let wanted = site_domains(&s.config);
        let mut tx = self.pool().begin().await.map_err(db_err)?;

        // What the site listed before: an older conflict on one of those
        // (from before this table) never blocks saving the site.
        let before: Option<String> = sqlx::query_scalar("SELECT config FROM sites WHERE id = $1")
            .bind(&s.id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?;
        let before = before.and_then(|c| serde_json::from_str(&c).ok()).map(|c| site_domains(&c)).unwrap_or_default();

        sqlx::query(UPSERT_SITE)
            .bind(&s.id)
            .bind(&ws)
            .bind(&s.name)
            .bind(s.config.to_string())
            .bind(s.edge_status.to_string())
            .bind(s.created_at.0)
            .bind(s.updated_at.0)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        sqlx::query("DELETE FROM site_domains WHERE site_id = $1")
            .bind(&s.id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        for d in &wanted {
            let Some(owner) = claim_domain(&mut tx, &ws, d, &s.id).await? else { continue };

            if before.contains(d) {
                continue;
            }

            // Dropping the transaction rolls everything back.
            return Ok(Err(model::DomainTaken { domain: d.clone(), site_id: owner }));
        }

        tx.commit().await.map_err(db_err)?;

        Ok(Ok(()))
    }

    async fn claim_all_site_domains(&self) -> DomainResult<Vec<model::DomainTaken>> {
        let mut conflicts = Vec::new();
        let sites = self.list_sites().await?;
        let mut tx = self.pool().begin().await.map_err(db_err)?;

        for site in sites {
            let ws = site.workspace_id.to_string();

            for d in site_domains(&site.config) {
                if let Some(owner) = claim_domain(&mut tx, &ws, &d, &site.id).await? {
                    conflicts.push(model::DomainTaken { domain: d, site_id: owner });
                }
            }
        }

        tx.commit().await.map_err(db_err)?;

        Ok(conflicts)
    }

    async fn get_site(&self, id: &str) -> DomainResult<Option<Site>> {
        let r = sqlx::query("SELECT * FROM sites WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(site_row).transpose()
    }

    async fn list_sites(&self) -> DomainResult<Vec<Site>> {
        let rows = sqlx::query("SELECT * FROM sites ORDER BY name").fetch_all(self.pool()).await.map_err(db_err)?;
        rows.iter().map(site_row).collect()
    }

    async fn delete_site(&self, id: &str) -> DomainResult<()> {
        let mut tx = self.pool().begin().await.map_err(db_err)?;
        sqlx::query("DELETE FROM site_domains WHERE site_id = $1").bind(id).execute(&mut *tx).await.map_err(db_err)?;
        sqlx::query("DELETE FROM sites WHERE id = $1").bind(id).execute(&mut *tx).await.map_err(db_err)?;

        tx.commit().await.map_err(db_err)
    }
}
