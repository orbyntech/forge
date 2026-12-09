//! Package, app, log-follow and container requests.

use forge_agent::helper::HelperResponse;

#[cfg(unix)]
pub(super) async fn package_request(
    package: &str,
    version: &str,
    action: &str,
    params: &std::collections::BTreeMap<String, String>,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<String>>,
) -> HelperResponse {
    match forge_catalog::validate(package, version, action, params) {
        Ok(v) => forge_agent::apps::recipes::run(&v, progress).await,
        Err(e) => HelperResponse::failed(e),
    }
}

#[cfg(not(unix))]
pub(super) async fn package_request(
    _: &str,
    _: &str,
    _: &str,
    _: &std::collections::BTreeMap<String, String>,
    _: Option<&tokio::sync::mpsc::UnboundedSender<String>>,
) -> HelperResponse {
    HelperResponse::failed("packages are not supported on this OS yet")
}

#[cfg(unix)]
pub(super) async fn app_request(
    action: &str,
    spec: &forge_catalog::AppSpec,
    tail: u32,
    registry_auth: Option<&forge_catalog::swarm::RegistryAuth>,
) -> HelperResponse {
    match forge_agent::apps::run(action, spec, tail, registry_auth).await {
        Ok(data) => {
            HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(data) }
        }
        Err(e) => HelperResponse::failed(e),
    }
}

#[cfg(unix)]
pub(super) async fn follow_request(
    spec: &forge_catalog::AppSpec,
    cursor: &str,
    progress: Option<&tokio::sync::mpsc::UnboundedSender<String>>,
) -> HelperResponse {
    let emit = |l: &str| {
        if let Some(p) = progress {
            let _ = p.send(l.to_owned());
        }
    };

    match forge_agent::apps::follow(spec, cursor, &emit).await {
        Ok(data) => {
            HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(data) }
        }
        Err(e) => HelperResponse::failed(e),
    }
}

#[cfg(not(unix))]
pub(super) async fn follow_request(
    _: &forge_catalog::AppSpec,
    _: &str,
    _: Option<&tokio::sync::mpsc::UnboundedSender<String>>,
) -> HelperResponse {
    HelperResponse::failed("services are not supported on this OS yet")
}

#[cfg(not(unix))]
pub(super) async fn app_request(
    _: &str,
    _: &forge_catalog::AppSpec,
    _: u32,
    _: Option<&forge_catalog::swarm::RegistryAuth>,
) -> HelperResponse {
    HelperResponse::failed("services are not supported on this OS yet")
}

#[cfg(unix)]
pub(super) async fn container_request(op: &forge_agent::helper::ContainerOp) -> HelperResponse {
    match forge_agent::docker::run(op).await {
        Ok(data) => {
            HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(data) }
        }
        Err(e) => HelperResponse::failed(e),
    }
}

#[cfg(not(unix))]
pub(super) async fn container_request(_: &forge_agent::helper::ContainerOp) -> HelperResponse {
    HelperResponse::failed("containers are not supported on this OS yet")
}
