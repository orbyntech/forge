//! Resolving environments, stacks and services by id or name, and reading inputs.

use std::str::FromStr;

use serde_json::Value;

use crate::Global;
use crate::api::Api;
pub(crate) use crate::encode::enc;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

pub(crate) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

pub(crate) fn looks_like_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().filter(|&b| b == b'-').count() == 4
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A typed id the server returned in an earlier response (a lookup by
/// name), for a request body that holds the typed id.
pub(crate) fn response_id<T: FromStr>(id: &str) -> Result<T> {
    id.parse().map_err(|_| CliError::new(Exit::General, format!("the server returned an invalid id `{id}`")))
}

/// An environment id from an id or a name.
pub(crate) async fn resolve_environment(api: &mut Api, ns: &str) -> Result<String> {
    if looks_like_id(ns) {
        return Ok(ns.to_owned());
    }

    let all = api.get("/api/v1/environments").await?;
    let m: Vec<&Value> = all.as_array().into_iter().flatten().filter(|n| n["name"].as_str() == Some(ns)).collect();
    match m.as_slice() {
        [one] => Ok(one["id"].as_str().unwrap_or_default().to_owned()),
        [] => Err(CliError::new(Exit::NotFound, format!("no environment named `{ns}`"))),
        _ => Err(CliError::usage(format!("`{ns}` is ambiguous; use the environment id")).with_code("ambiguous")),
    }
}

/// The text of a file, or of stdin for `-`. `@file` works as well, as in the
/// flags that take a value or a file.
pub(crate) fn read_text(spec: &str) -> Result<String> {
    if spec == "-" {
        return Ok(std::io::read_to_string(std::io::stdin())?);
    }

    // A file whose own name begins with `@` still opens.
    let path = spec.strip_prefix('@').filter(|_| !std::path::Path::new(spec).exists()).unwrap_or(spec);

    std::fs::read_to_string(path).map_err(|e| CliError::usage(format!("{spec}: {e}")))
}

pub(crate) fn read_env(path: Option<&std::path::Path>) -> Result<Option<String>> {
    path.map(|p| std::fs::read_to_string(p).map_err(|e| CliError::usage(format!("{}: {e}", p.display())))).transpose()
}

/// A stack by id, or by name (unique in the environment if one is given).
pub(crate) async fn resolve_stack(api: &mut Api, stack: &str, environment: Option<&str>) -> Result<Value> {
    if looks_like_id(stack) {
        return api.get(&format!("/api/v1/stacks/{stack}")).await;
    }

    let path = match environment {
        Some(ns) => format!("/api/v1/stacks?environment_id={}", resolve_environment(api, ns).await?),
        None => "/api/v1/stacks".to_owned(),
    };

    let all = api.get(&path).await?;
    let m: Vec<&Value> =
        all.as_array().into_iter().flatten().filter(|s| s["stack"]["name"].as_str() == Some(stack)).collect();

    match m.as_slice() {
        [one] => api.get(&format!("/api/v1/stacks/{}", one["stack"]["id"].as_str().unwrap_or_default())).await,
        [] => Err(CliError::new(Exit::NotFound, format!("no stack named `{stack}` that you can see"))),
        many => Err(CliError::usage(format!(
            "`{stack}` is in {} environments; pass --environment or use the id: {}",
            many.len(),
            many.iter().filter_map(|s| s["stack"]["id"].as_str()).collect::<Vec<_>>().join(", ")
        ))
        .with_code("ambiguous")),
    }
}

pub(crate) async fn resolve_app(api: &mut Api, app: &str, environment: Option<&str>) -> Result<Value> {
    if looks_like_id(app) {
        return api.get(&format!("/api/v1/services/{app}")).await;
    }

    let path = match environment {
        Some(ns) => format!("/api/v1/services?environment_id={}", resolve_environment(api, ns).await?),
        None => "/api/v1/services".to_owned(),
    };

    let all = api.get(&path).await?;
    let m: Vec<&Value> = all.as_array().into_iter().flatten().filter(|a| a["name"].as_str() == Some(app)).collect();
    match m.as_slice() {
        [one] => api.get(&format!("/api/v1/services/{}", one["id"].as_str().unwrap_or_default())).await,
        [] => Err(CliError::new(Exit::NotFound, format!("no service named `{app}` that you can see"))),
        many => Err(CliError::usage(format!(
            "`{app}` matches {} services; pass --environment or use the id: {}",
            many.len(),
            many.iter().filter_map(|a| a["id"].as_str()).collect::<Vec<_>>().join(", ")
        ))
        .with_code("ambiguous")),
    }
}
