//! DNS operations against the node's local PowerDNS API.

use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::Request;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

/// DNS operations against the node's local PowerDNS API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum DnsOp {
    Zones,
    CreateZone { zone: String, nameservers: Vec<String> },
    DeleteZone { zone: String },
    Records { zone: String },
    SetRecords { zone: String, name: String, rtype: String, ttl: u32, contents: Vec<String> },
    DeleteRecords { zone: String, name: String, rtype: String },
}

const RTYPES: &[&str] = &["A", "AAAA", "CNAME", "TXT", "MX", "NS", "SRV", "CAA"];

fn fqdn_ok(n: &str) -> bool {
    n.ends_with('.')
        && n.len() <= 254
        && n.trim_end_matches('.').split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'*')
        })
}

impl DnsOp {
    /// Checks the zone and record names before the operation runs.
    pub fn validate(&self) -> AgentResult<()> {
        let zone_ok = |z: &str| {
            if fqdn_ok(z) { Ok(()) } else { Err(AgentError::invalid(format!("invalid zone `{z}` (use example.com.)"))) }
        };

        match self {
            Self::Zones => Ok(()),
            Self::CreateZone { zone, nameservers } => {
                zone_ok(zone)?;

                if nameservers.iter().any(|n| !fqdn_ok(n)) {
                    return Err(AgentError::invalid("name servers must be fully qualified (ns1.example.com.)"));
                }

                Ok(())
            }
            Self::DeleteZone { zone } | Self::Records { zone } => zone_ok(zone),
            Self::SetRecords { zone, name, rtype, ttl, contents } => {
                zone_ok(zone)?;

                if !fqdn_ok(name) || !name.ends_with(zone.as_str()) {
                    return Err(AgentError::invalid(format!("`{name}` must be a fully qualified name inside {zone}")));
                }

                if !RTYPES.contains(&rtype.as_str()) {
                    return Err(AgentError::invalid(format!("record type {rtype} is not supported")));
                }

                if *ttl < 30 || *ttl > 604_800 || contents.is_empty() || contents.len() > 50 {
                    return Err(AgentError::invalid("ttl 30–604800 and 1–50 values"));
                }

                if contents.iter().any(|c| c.is_empty() || c.len() > 1024 || c.contains(['\n', '\r', '\0'])) {
                    return Err(AgentError::invalid("record values must be single lines"));
                }

                Ok(())
            }
            Self::DeleteRecords { zone, name, rtype } => {
                zone_ok(zone)?;

                if fqdn_ok(name) && RTYPES.contains(&rtype.as_str()) {
                    Ok(())
                } else {
                    Err(AgentError::invalid("invalid record"))
                }
            }
        }
    }
}

fn pdns_env() -> AgentResult<(String, String)> {
    let text = std::fs::read_to_string("/etc/forge/pkgs/powerdns.env")
        .map_err(|_| AgentError::unsupported("PowerDNS is not installed on this node (App Store → PowerDNS)"))?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{k}=")).map(str::to_owned));
    let url = get("FORGE_PKG_POWERDNS_API_URL").ok_or_else(|| AgentError::failed("PowerDNS API URL missing"))?;
    let key = get("FORGE_PKG_POWERDNS_API_KEY").ok_or_else(|| AgentError::failed("PowerDNS API key missing"))?;

    Ok((url.trim_start_matches("http://").to_owned(), key))
}

async fn pdns(method: &str, path: &str, body: Option<Value>) -> AgentResult<Value> {
    let (addr, key) = pdns_env()?;
    let run = async {
        let stream = tokio::net::TcpStream::connect(&addr)
            .await
            .map_err(|e| AgentError::io(format!("PowerDNS API ({addr})"), e))?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
        tokio::spawn(conn);
        let req = Request::builder()
            .method(method)
            .uri(format!("http://{addr}/api/v1/servers/localhost{path}"))
            .header("Host", addr.as_str())
            .header("X-API-Key", key)
            .header("Content-Type", "application/json")
            .body(Full::new(body.map_or_else(Bytes::new, |b| Bytes::from(b.to_string()))))?;
        let resp = sender.send_request(req).await?;
        let status = resp.status().as_u16();
        let bytes = resp.into_body().collect().await?.to_bytes();
        let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

        if (200..300).contains(&status) {
            Ok(v)
        } else {
            Err(AgentError::tool(format!(
                "PowerDNS: {} (HTTP {status})",
                v["error"].as_str().unwrap_or("request failed")
            )))
        }
    };

    tokio::time::timeout(Duration::from_secs(20), run)
        .await
        .map_err(|_| AgentError::tool("PowerDNS did not respond"))?
}

pub(super) async fn dns(op: &DnsOp) -> AgentResult<Value> {
    op.validate()?;

    match op {
        DnsOp::Zones => {
            let v = pdns("GET", "/zones", None).await?;
            Ok(Value::Array(
                v.as_array()
                    .map(|a| {
                        a.iter()
                            .map(|z| json!({ "name": z["name"], "serial": z["serial"], "kind": z["kind"] }))
                            .collect()
                    })
                    .unwrap_or_default(),
            ))
        }
        DnsOp::CreateZone { zone, nameservers } => {
            pdns("POST", "/zones", Some(json!({ "name": zone, "kind": "Native", "nameservers": nameservers }))).await?;
            Ok(json!({ "zone": zone, "done": "created" }))
        }
        DnsOp::DeleteZone { zone } => {
            pdns("DELETE", &format!("/zones/{zone}"), None).await?;
            Ok(json!({ "zone": zone, "done": "deleted" }))
        }
        DnsOp::Records { zone } => {
            let v = pdns("GET", &format!("/zones/{zone}"), None).await?;
            let rr: Vec<Value> = v["rrsets"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|r| json!({ "name": r["name"], "type": r["type"], "ttl": r["ttl"], "contents": r["records"].as_array().map(|x| x.iter().map(|c| c["content"].clone()).collect::<Vec<_>>()) }))
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!({ "zone": zone, "records": rr }))
        }
        DnsOp::SetRecords { zone, name, rtype, ttl, contents } => {
            let records: Vec<Value> = contents.iter().map(|c| json!({ "content": c, "disabled": false })).collect();
            pdns("PATCH", &format!("/zones/{zone}"), Some(json!({ "rrsets": [{ "name": name, "type": rtype, "ttl": ttl, "changetype": "REPLACE", "records": records }] }))).await?;
            Ok(json!({ "name": name, "type": rtype, "done": "set" }))
        }
        DnsOp::DeleteRecords { zone, name, rtype } => {
            pdns(
                "PATCH",
                &format!("/zones/{zone}"),
                Some(json!({ "rrsets": [{ "name": name, "type": rtype, "changetype": "DELETE" }] })),
            )
            .await?;
            Ok(json!({ "name": name, "type": rtype, "done": "deleted" }))
        }
    }
}

/// Runs one DNS operation for the helper.
pub async fn dns_action(op: &DnsOp) -> AgentResult<Value> {
    dns(op).await
}
