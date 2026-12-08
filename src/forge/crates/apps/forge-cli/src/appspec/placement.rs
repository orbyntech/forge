//! Placement flags and the instances body.

use serde_json::{Value, json};

use crate::error::{CliError, Result};

/// The role of a placed instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Active,
    Standby,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Standby => "standby",
        }
    }
}

/// `--node <node>[:active|standby]`: the node and its role (`default` when
/// no role is given).
pub fn parse_placement(spec: &str, default: Role) -> Result<(String, Role)> {
    let (node, role) = match spec.rsplit_once(':') {
        None => (spec, default),
        Some((n, "active")) => (n, Role::Active),
        Some((n, "standby")) => (n, Role::Standby),
        Some((_, other)) => {
            return Err(CliError::usage(format!("--node {spec}: role `{other}` is not active or standby")));
        }
    };

    if node.is_empty() {
        return Err(CliError::usage(format!("--node {spec}: name the node")));
    }

    Ok((node.to_owned(), role))
}

/// The body of `PUT /services/{id}/instances` from resolved placements.
pub fn placement_body(placements: &[(String, Role)]) -> Value {
    Value::Array(placements.iter().map(|(id, role)| json!({ "server_id": id, "role": role.as_str() })).collect())
}
