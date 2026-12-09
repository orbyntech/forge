//! Vendor release lines (endoflife.date): fetched daily, stored, and
//! matched to installations.

use std::collections::BTreeMap;
use std::time::Duration;

use forge_catalog::versions::compare;
use forge_core::DomainResult;
use forge_core::Timestamp;
use forge_core::model::PackageRelease;
use serde_json::Value;

use super::PackageUpdates;

/// How old vendor release data may get before it is fetched again.
const RELEASES_MAX_AGE_MS: i64 = 20 * 3600 * 1000;
const RELEASES_URL: &str = "https://endoflife.date/api";

impl PackageUpdates {
    /// Stored vendor release lines per product, newest line first.
    pub async fn releases_by_product(&self) -> DomainResult<BTreeMap<String, Vec<PackageRelease>>> {
        let mut by: BTreeMap<String, Vec<PackageRelease>> = BTreeMap::new();

        for r in self.installations.list_releases().await? {
            by.entry(r.product.clone()).or_default().push(r);
        }

        // Newest line first (the store orders by text).
        for list in by.values_mut() {
            list.sort_by(|a, b| compare(&b.line, &a.line));
        }

        Ok(by)
    }

    /// Fetches vendor release lines for every catalog product (skipping fresh ones
    /// unless `force`). Failures keep the previous data.
    pub async fn refresh_releases(&self, force: bool) {
        let now = self.clock.now();

        let stored = match self.releases_by_product().await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "cannot read stored release data; skipping the refresh");

                return;
            }
        };

        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("orbyn-forge/", env!("CARGO_PKG_VERSION")))
            .build()
        else {
            return;
        };

        let mut products: Vec<&str> =
            forge_catalog::CATALOG.iter().map(|p| p.upstream).filter(|u| !u.is_empty()).collect();
        products.sort_unstable();
        products.dedup();

        for product in products {
            let fresh = stored
                .get(product)
                .and_then(|r| r.first())
                .is_some_and(|r| now.0 - r.fetched_at.0 < RELEASES_MAX_AGE_MS);

            if fresh && !force {
                continue;
            }

            let doc = match client.get(format!("{RELEASES_URL}/{product}.json")).send().await {
                Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(),
                Ok(r) => {
                    tracing::warn!(product, status = %r.status(), "release data unavailable");
                    None
                }
                Err(e) => {
                    // reqwest's Display hides the cause (DNS, TLS roots, …).
                    let mut chain = e.to_string();
                    let mut src = std::error::Error::source(&e);

                    while let Some(s) = src {
                        chain.push_str(": ");
                        chain.push_str(&s.to_string());
                        src = s.source();
                    }

                    tracing::warn!(product, error = %chain, "release data unavailable (outbound HTTPS needs the system CA bundle, e.g. ca-certificates)");
                    None
                }
            };

            let releases = doc.map(|d| parse_releases(product, &d, now)).unwrap_or_default();
            if !releases.is_empty()
                && let Err(e) = self.installations.put_releases(product, &releases).await
            {
                tracing::warn!(product, error = %e, "cannot store release data");
            }
        }
    }
}

/// A string, or a boolean rendered as `true`/`false`.
fn text_or_bool(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Parses an endoflife.date product document.
#[must_use]
pub fn parse_releases(product: &str, doc: &Value, now: Timestamp) -> Vec<PackageRelease> {
    doc.as_array()
        .map(|cycles| {
            cycles
                .iter()
                .filter_map(|c| {
                    let line = match &c["cycle"] {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        _ => return None,
                    };

                    Some(PackageRelease {
                        product: product.to_owned(),
                        line,
                        latest: text_or_bool(&c["latest"]).unwrap_or_default(),
                        // `lts` is `true`, `false` or the date the line became LTS.
                        lts: matches!(&c["lts"], Value::Bool(true) | Value::String(_)),
                        released_at: text_or_bool(&c["releaseDate"]),
                        latest_at: text_or_bool(&c["latestReleaseDate"]),
                        eol: text_or_bool(&c["eol"]),
                        support_until: text_or_bool(&c["support"]),
                        fetched_at: now,
                    })
                })
                .take(64)
                .collect()
        })
        .unwrap_or_default()
}
