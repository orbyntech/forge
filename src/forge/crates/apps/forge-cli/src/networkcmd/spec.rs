//! The plan `set` saves: endpoint flags and the flags laid over the saved plan.

use std::collections::BTreeMap;

use forge_catalog::fabric::{Cidr, FabricMode, FabricSpec};

use super::views::Suggestion;
use crate::error::{CliError, Result};

/// The WireGuard port when neither the flag nor a saved network gives one.
pub(super) const DEFAULT_PORT: u16 = 51820;

/// Parses `<node>=<host>:<port>`.
pub(super) fn parse_endpoint(spec: &str) -> Result<(String, String)> {
    let bad = |why: &str| CliError::usage(format!("--endpoint {spec}: {why}"));
    let (node, addr) = spec.split_once('=').ok_or_else(|| bad("write it as <node>=<host>:<port>"))?;
    let (host, port) = addr.rsplit_once(':').ok_or_else(|| bad("the endpoint needs a port"))?;

    if node.is_empty() || host.is_empty() {
        return Err(bad("name the node and the host"));
    }

    if port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
        return Err(bad("the port is a number from 1 to 65535"));
    }

    Ok((node.to_owned(), addr.to_owned()))
}

/// The flags of `set`, applied to the saved plan or a new one.
pub(super) struct SetArgs {
    pub(super) subnet: Option<Cidr>,
    pub(super) domain: Option<String>,
    pub(super) port: Option<u16>,
    pub(super) endpoints: Option<BTreeMap<String, String>>,
}

/// The plan to save: `saved` (if any) with the flags laid over it; a new
/// plan takes the suggestion for what the flags leave out.
pub(super) fn merged_spec(
    saved: Option<FabricSpec>,
    args: SetArgs,
    suggestion: Option<&Suggestion>,
) -> Result<FabricSpec> {
    let mut spec = match saved {
        Some(s) => s,
        None => {
            let s = suggestion.ok_or_else(|| CliError::usage("pass --subnet and --domain"))?;
            let subnet = s.subnet.parse::<Cidr>().map_err(CliError::usage)?;

            FabricSpec {
                subnet,
                mode: FabricMode::Mesh,
                domain: s.domain.clone(),
                port: DEFAULT_PORT,
                endpoints: BTreeMap::new(),
            }
        }
    };

    // The retired routed mode becomes the mesh when saved again.
    spec.mode = FabricMode::Mesh;

    if let Some(subnet) = args.subnet {
        spec.subnet = subnet;
    }

    if let Some(domain) = args.domain {
        spec.domain = domain;
    }

    if let Some(port) = args.port {
        spec.port = port;
    }

    if let Some(endpoints) = args.endpoints {
        spec.endpoints = endpoints;
    }

    spec.validate().map_err(CliError::usage)?;

    Ok(spec)
}
