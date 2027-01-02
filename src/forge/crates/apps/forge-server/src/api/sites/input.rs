//! The site input: DNS, placement, resolving, checks and authorization.

use forge_catalog::SiteSpec;
use forge_catalog::ingress::Target;
use forge_catalog::sites::QueryLogging;
use forge_core::model::Site;
use forge_core::{Action, EntityKind, EntityRef, ServerId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::areas::IngressArea;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// DNS settings of an endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DnsConfig {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    /// `example.com.`
    pub zone: String,
    #[serde(default = "ttl")]
    pub ttl: u32,
    /// `round_robin` (all addresses) or `active_standby` (the first one).
    #[serde(default = "rr")]
    pub mode: String,
    /// Public addresses of the edge nodes (A / AAAA).
    pub addresses: Vec<String>,
}
pub(crate) const fn ttl() -> u32 {
    300
}
pub(crate) fn rr() -> String {
    "round_robin".into()
}

/// Where an endpoint is served: one or more nodes with Nginx, or a
/// cluster's edge group (its ingress profile decides the edges).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Placement {
    Nodes {
        #[schemars(with = "Vec<String>")]
        server_ids: Vec<ServerId>,
    },
    Cluster {
        #[schemars(with = "String")]
        cluster_id: forge_core::ClusterId,
    },
}

/// Body of a create or update request.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SiteInput {
    #[serde(flatten)]
    #[schemars(with = "serde_json::Value")]
    pub spec: SiteSpec,
    /// What the access log keeps of query strings (`full`, `masked` or
    /// `off`). Left out, a new endpoint gets `masked` and an existing one
    /// keeps what it has.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub access_log_query: Option<QueryLogging>,
    /// Send `Strict-Transport-Security` on HTTPS. Left out, a new endpoint
    /// follows its cluster's setting (on without a cluster) and an existing
    /// one keeps what it has.
    #[serde(default)]
    pub hsts: Option<bool>,
    /// Explicit edge nodes; ignored when `cluster_id` is set (the cluster's
    /// ingress profile decides).
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub edges: Vec<ServerId>,
    /// Serve this endpoint from a cluster's ingress profile.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<forge_core::ClusterId>,
    /// Typed upstreams (Forge service, node port, external), resolved to
    /// `host:port` into `upstreams` / `standby` when saved.
    #[serde(default)]
    #[schemars(with = "Vec<serde_json::Value>")]
    pub targets: Vec<Target>,
    #[serde(default)]
    #[schemars(with = "Vec<serde_json::Value>")]
    pub standby_targets: Vec<Target>,
    #[serde(default)]
    pub dns: Option<DnsConfig>,
    /// Where the endpoint is served; replaces `edges` / `cluster_id`, which
    /// older clients still send.
    #[serde(default)]
    pub placement: Option<Placement>,
}

/// The stored `config` of a site row.
#[derive(Debug, Serialize)]
pub(crate) struct StoredConfig<'a> {
    pub(crate) spec: &'a SiteSpec,
    pub(crate) placement: Option<&'a Placement>,
    pub(crate) edges: &'a [ServerId],
    pub(crate) cluster_id: Option<forge_core::ClusterId>,
    pub(crate) targets: &'a [Target],
    pub(crate) standby_targets: &'a [Target],
    pub(crate) dns: Option<&'a DnsConfig>,
}

impl SiteInput {
    /// Settles the options that a request may leave out: what it asks for,
    /// else what the endpoint has `stored`, else secrets are masked in the
    /// access log and [`resolve`] asks the cluster about HSTS.
    pub(crate) fn settle(&mut self, stored: Option<&SiteSpec>) {
        let logging = self.access_log_query.or(stored.map(|s| s.access_log_query));
        self.spec.access_log_query = logging.unwrap_or(QueryLogging::Masked);
        self.hsts = self.hsts.or(stored.map(|s| s.hsts));
        self.spec.hsts = self.hsts.unwrap_or(true);
    }
}

/// Reads the placement (or the older `edges` / `cluster_id` fields), fills
/// the edges (and HSTS, when nobody chose) from the cluster profile, resolves typed targets and writes out
/// `private` in the allow list.
pub(crate) async fn resolve(state: &IngressArea, ws: forge_core::WorkspaceId, input: &mut SiteInput) -> ApiResult<()> {
    input.spec.expand_private();

    match input.placement.clone() {
        Some(Placement::Cluster { cluster_id }) => input.cluster_id = Some(cluster_id),
        Some(Placement::Nodes { server_ids }) => {
            input.cluster_id = None;
            input.edges = server_ids;
        }
        None => {
            input.placement = Some(match input.cluster_id {
                Some(cluster_id) => Placement::Cluster { cluster_id },
                None => Placement::Nodes { server_ids: input.edges.clone() },
            });
        }
    }

    if let Some(c) = input.cluster_id {
        let cluster = state.sites.workspace_cluster(c, ws).await?;

        let (profile, _) =
            state.profiles.load(c).await?.ok_or_else(|| {
                ApiError::bad_request("this cluster has no ingress profile yet (Ingress → Configure)")
            })?;
        let ingress = profile.ingress.ok_or_else(|| ApiError::bad_request("this cluster's profile has no ingress"))?;

        if input.hsts.is_none() {
            input.spec.hsts = ingress.nginx.hsts;
        }

        input.edges = ingress
            .edges
            .iter()
            .map(|e| e.server_id.parse().map_err(|_| ApiError::bad_request("invalid edge id")))
            .collect::<ApiResult<_>>()?;

        if input.edges.is_empty() {
            return Err(ApiError::bad_request(format!(
                "cluster {}'s edge group has no edge nodes yet: add one on the cluster's ingress profile",
                cluster.name
            )));
        }
    }

    let typed_rules = input.spec.rules.iter().any(|r| !r.targets.is_empty() || !r.standby_targets.is_empty());
    if input.targets.is_empty() && input.standby_targets.is_empty() && !typed_rules {
        return Ok(());
    }

    let r = forge_ingress::routing::Resolver::new(&state.routing).await?.for_edges(&input.edges);
    r.resolve_spec(&state.routing, &mut input.spec, &input.targets, &input.standby_targets).await?;

    Ok(())
}

pub(crate) fn check(input: &SiteInput) -> ApiResult<()> {
    input.spec.validate().map_err(ApiError::bad_request)?;

    // Endpoints saved before still apply, with a warning.
    if let Some(e) = input.spec.unreachable_access_rule() {
        return Err(ApiError::bad_request(format!("custom configuration, {e}")));
    }

    if input.edges.is_empty() {
        return Err(ApiError::bad_request("choose the node that serves this endpoint (a node with Nginx installed)"));
    }

    if let Some(d) = &input.dns {
        if !d.zone.ends_with('.') {
            return Err(ApiError::bad_request("DNS zone must end with a dot, e.g. example.com."));
        }

        if d.addresses.is_empty() || d.addresses.iter().any(|a| a.parse::<std::net::IpAddr>().is_err()) {
            return Err(ApiError::bad_request("DNS needs the edge nodes' public IP addresses"));
        }

        if !matches!(d.mode.as_str(), "round_robin" | "active_standby") {
            return Err(ApiError::bad_request("DNS mode: round_robin or active_standby"));
        }

        let zone = d.zone.trim_end_matches('.');
        if let Some(bad) = input.spec.domains.iter().find(|x| *x != zone && !x.ends_with(&format!(".{zone}"))) {
            return Err(ApiError::bad_request(format!("{bad} is not inside zone {}", d.zone)));
        }
    }

    Ok(())
}

/// An uploaded certificate must exist in this workspace and cover every domain.
pub(crate) async fn check_certificate(
    state: &IngressArea,
    ws: forge_core::WorkspaceId,
    input: &SiteInput,
) -> ApiResult<()> {
    if input.spec.material.is_some() {
        return Err(ApiError::bad_request("certificate material is added by Forge"));
    }

    if input.spec.tls != forge_catalog::sites::Tls::Uploaded {
        return Ok(());
    }

    let cert = super::certificates::load(state, ws, &input.spec.cert_id).await?;
    if let Some(d) = input.spec.domains.iter().find(|d| !super::certificates::covers(&cert.domains, d)) {
        return Err(ApiError::bad_request(format!("certificate “{}” does not cover {d}", cert.name)));
    }

    if cert.not_after <= state.clock.now() {
        return Err(ApiError::bad_request(format!("certificate “{}” has expired", cert.name)));
    }

    Ok(())
}

/// A non-empty custom block runs as root inside nginx: saving one needs
/// `server.command` (MFA) on every edge it goes to.
pub(crate) async fn authorize_custom(caller: &Caller, custom: &str, edges: &[ServerId]) -> ApiResult<()> {
    if custom.trim().is_empty() {
        return Ok(());
    }

    for e in edges {
        caller.authorize(Action::ServerCommand, EntityRef::server(*e)).await?;
    }

    Ok(())
}

pub(crate) fn config_of(input: &SiteInput) -> ApiResult<Value> {
    let config = StoredConfig {
        spec: &input.spec,
        placement: input.placement.as_ref(),
        edges: &input.edges,
        cluster_id: input.cluster_id,
        targets: &input.targets,
        standby_targets: &input.standby_targets,
        dns: input.dns.as_ref(),
    };
    Ok(serde_json::to_value(config).map_err(forge_core::DomainError::internal)?)
}

/// A static directory is served by nginx (root) from every edge: it must be
/// inside an approved file root there, and the caller needs `file.read`.
pub(crate) async fn authorize_static(
    state: &IngressArea,
    caller: &Caller,
    spec: &SiteSpec,
    edges: &[ServerId],
) -> ApiResult<()> {
    if spec.static_roots().is_empty() {
        return Ok(());
    }

    for e in edges {
        caller.authorize(Action::FileRead, EntityRef::server(*e)).await?;
    }

    Ok(state.endpoints.check_static_roots(edges, spec).await?)
}

/// A site as the console sees it: basic-auth hashes stay on the server.
pub(crate) fn redacted(mut site: Site) -> Site {
    forge_ingress::endpoints::redact(&mut site.config);
    site
}

/// What an endpoint lives on: its cluster (when it has one) and its edge
/// nodes. `view` on any of them shows the endpoint.
pub(crate) fn site_scopes(site: &Site) -> Vec<EntityRef> {
    let cluster = site.config["cluster_id"]
        .as_str()
        .and_then(|c| c.parse::<forge_core::ClusterId>().ok())
        .map(|c| EntityRef::new(EntityKind::Cluster, c));
    let edges = site.config["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str()?.parse::<ServerId>().ok())
        .map(EntityRef::server);

    cluster.into_iter().chain(edges).collect()
}
