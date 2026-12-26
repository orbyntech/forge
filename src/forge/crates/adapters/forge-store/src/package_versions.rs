//! The version catalog's lists and the update notices (D-323).

use async_trait::async_trait;
use forge_core::package_versions::{ImageTags, ListState, NodeBuilds, PackageVersionRepository, UpdateNotice};
use forge_core::{DomainError, DomainResult, Timestamp};
use serde::de::DeserializeOwned;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn typed<T: DeserializeOwned>(r: &AnyRow, col: &str) -> DomainResult<T> {
    serde_json::from_value(json(r, col)?).map_err(DomainError::internal)
}

fn state(r: &AnyRow) -> DomainResult<ListState> {
    Ok(ListState {
        checked_at: opt_int(r, "checked_at")?.map(Timestamp),
        attempted_at: opt_int(r, "attempted_at")?.map(Timestamp),
        error: opt_text(r, "error")?,
    })
}

fn builds_row(r: &AnyRow) -> DomainResult<NodeBuilds> {
    let by = opt_text(r, "requested_by")?;

    Ok(NodeBuilds {
        server_id: parsed(r, "server_id")?,
        package: text(r, "package")?,
        channel: text(r, "channel")?,
        builds: typed(r, "builds")?,
        state: state(r)?,
        requested_by: by.map(|b| serde_json::from_str(&b)).transpose().map_err(DomainError::internal)?,
    })
}

#[async_trait]
impl PackageVersionRepository for Store {
    async fn image_tags(&self, image: &str) -> DomainResult<Option<ImageTags>> {
        let r = sqlx::query("SELECT * FROM image_tags WHERE image = $1")
            .bind(image)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        r.map(|r| Ok(ImageTags { image: text(&r, "image")?, tags: typed(&r, "tags")?, state: state(&r)? })).transpose()
    }

    async fn put_image_tags(&self, t: &ImageTags) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO image_tags (image, tags, checked_at, attempted_at, error) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (image) DO UPDATE SET tags = $2, checked_at = $3, attempted_at = $4, error = $5",
        )
        .bind(&t.image)
        .bind(serde_json::to_string(&t.tags).map_err(DomainError::internal)?)
        .bind(t.state.checked_at.map(|t| t.0))
        .bind(t.state.attempted_at.map(|t| t.0))
        .bind(t.state.error.clone())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn node_builds(&self, package: Option<&str>) -> DomainResult<Vec<NodeBuilds>> {
        let rows = match package {
            Some(p) => {
                sqlx::query("SELECT * FROM node_package_builds WHERE package = $1 ORDER BY server_id, channel")
                    .bind(p)
                    .fetch_all(self.pool())
                    .await
            }
            None => {
                sqlx::query("SELECT * FROM node_package_builds ORDER BY server_id, package, channel")
                    .fetch_all(self.pool())
                    .await
            }
        }
        .map_err(db_err)?;

        rows.iter().map(builds_row).collect()
    }

    async fn put_node_builds(&self, b: &NodeBuilds) -> DomainResult<()> {
        let by = b.requested_by.as_ref().map(serde_json::to_string).transpose().map_err(DomainError::internal)?;

        sqlx::query(
            "INSERT INTO node_package_builds (server_id, package, channel, builds, checked_at, attempted_at, error,
                                              requested_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (server_id, package, channel) DO UPDATE
                 SET builds = $4, checked_at = $5, attempted_at = $6, error = $7, requested_by = $8",
        )
        .bind(b.server_id.to_string())
        .bind(&b.package)
        .bind(&b.channel)
        .bind(serde_json::to_string(&b.builds).map_err(DomainError::internal)?)
        .bind(b.state.checked_at.map(|t| t.0))
        .bind(b.state.attempted_at.map(|t| t.0))
        .bind(b.state.error.clone())
        .bind(by)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn update_notices(&self) -> DomainResult<Vec<UpdateNotice>> {
        let rows = sqlx::query("SELECT * FROM package_update_notices").fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter()
            .map(|r| {
                Ok(UpdateNotice {
                    installation_id: parsed(r, "installation_id")?,
                    skipped: opt_text(r, "skipped")?,
                    snoozed_until: opt_int(r, "snoozed_until")?.map(Timestamp),
                    previous: opt_text(r, "previous")?,
                })
            })
            .collect()
    }

    async fn put_update_notice(&self, n: &UpdateNotice) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO package_update_notices (installation_id, skipped, snoozed_until, previous)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (installation_id) DO UPDATE
                 SET skipped = $2, snoozed_until = $3, previous = $4",
        )
        .bind(n.installation_id.to_string())
        .bind(n.skipped.clone())
        .bind(n.snoozed_until.map(|t| t.0))
        .bind(n.previous.clone())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }
}
