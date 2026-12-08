//! Node-side ingress operations run by the root helper.

use serde::{Deserialize, Serialize};

use super::*;

/// Node-side ingress operations (run by the root helper).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum IngressOp {
    /// Writes the global Nginx config (and keepalived when `keepalived` is
    /// set), runs `nginx -t`, reloads; restores the previous files on failure.
    Apply {
        nginx: Box<NginxSettings>,
        #[serde(default)]
        keepalived: Option<Box<KeepalivedNode>>,
    },
    /// Removes the global config and stops keepalived.
    Remove,
    /// Nginx / keepalived state and the VIPs held by this node.
    Status {
        #[serde(default)]
        vips: Vec<String>,
    },
}

/// What one edge needs to render its keepalived config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepalivedNode {
    pub spec: IngressSpec,
    pub index: usize,
    /// VRRP PASS authentication (sent in clear by VRRP itself; not a secret
    /// of any value beyond keeping other routers out of the group).
    pub auth: String,
}

impl IngressOp {
    /// Checks the operation before it runs.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Apply { nginx, keepalived } => {
                nginx.validate()?;

                if let Some(k) = keepalived {
                    k.spec.validate()?;

                    if k.index >= k.spec.edges.len() || !k.spec.uses_vrrp() {
                        return Err("keepalived: invalid edge index or no VRRP in this profile".into());
                    }
                }

                Ok(())
            }
            Self::Remove => Ok(()),
            Self::Status { vips } => {
                if vips.len() > 32 || vips.iter().any(|v| !valid_vip(v)) {
                    return Err("invalid virtual IPs".into());
                }

                Ok(())
            }
        }
    }

    /// Ops that only read state.
    #[must_use]
    pub const fn is_read(&self) -> bool {
        matches!(self, Self::Status { .. })
    }
}
