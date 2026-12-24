//! systemd over the system D-Bus (`org.freedesktop.systemd1`).

use async_trait::async_trait;
use zbus::zvariant::OwnedObjectPath;

use super::{ServiceManager, ServiceState, valid_service_name};
use crate::error::{AgentError, AgentResult};

const DEST: &str = "org.freedesktop.systemd1";
const PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";

#[derive(Debug)]
pub(super) struct Systemd;

fn unit_name(name: &str) -> AgentResult<String> {
    if !valid_service_name(name) {
        return Err(AgentError::invalid(format!("invalid unit name `{name}`")));
    }

    Ok(if name.contains('.') { name.to_owned() } else { format!("{name}.service") })
}

#[async_trait]
impl ServiceManager for Systemd {
    async fn status(&self, name: &str) -> AgentResult<ServiceState> {
        let unit = unit_name(name)?;
        let conn = zbus::Connection::system().await?;
        let reply = match conn.call_method(Some(DEST), PATH, Some(MANAGER), "GetUnit", &(unit.as_str(),)).await {
            Ok(r) => r,
            Err(zbus::Error::MethodError(n, _, _)) if n.as_str().ends_with("NoSuchUnit") => {
                return Ok(ServiceState::NotFound);
            }
            Err(e) => return Err(e.into()),
        };

        let path: OwnedObjectPath = reply.body().deserialize()?;
        let proxy = zbus::Proxy::new(&conn, DEST, path, UNIT).await?;
        let active: String = proxy.get_property("ActiveState").await?;

        Ok(match active.as_str() {
            "active" | "reloading" => ServiceState::Running,
            "inactive" => ServiceState::Stopped,
            "activating" => ServiceState::Starting,
            "deactivating" => ServiceState::Stopping,
            "failed" => ServiceState::Failed,
            _ => ServiceState::Unknown,
        })
    }

    async fn restart(&self, name: &str) -> AgentResult<()> {
        let unit = unit_name(name)?;
        let conn = zbus::Connection::system().await?;

        conn.call_method(Some(DEST), PATH, Some(MANAGER), "RestartUnit", &(unit.as_str(), "replace"))
            .await
            .map(|_| ())
            .map_err(AgentError::from)
    }
}

/// A unit's `ActiveState` and its current `InvocationID` (hex), for health
/// checks (D-085). `None` when the unit doesn't exist. Read-only over D-Bus,
/// so the unprivileged agent can call it.
pub(super) async fn active_state(name: &str) -> AgentResult<Option<(String, String)>> {
    let unit = unit_name(name)?;
    let conn = zbus::Connection::system().await?;

    // `GetUnit` knows loaded units only, and systemd unloads a stopped one
    // that nothing refers to: `LoadUnit` tells "stopped" from "not there".
    let reply = match conn.call_method(Some(DEST), PATH, Some(MANAGER), "GetUnit", &(unit.as_str(),)).await {
        Err(zbus::Error::MethodError(n, _, _)) if n.as_str().ends_with("NoSuchUnit") => {
            conn.call_method(Some(DEST), PATH, Some(MANAGER), "LoadUnit", &(unit.as_str(),)).await?
        }
        r => r?,
    };

    let path: OwnedObjectPath = reply.body().deserialize()?;
    let proxy = zbus::Proxy::new(&conn, DEST, path, UNIT).await?;

    if proxy.get_property::<String>("LoadState").await? == "not-found" {
        return Ok(None);
    }

    let active: String = proxy.get_property("ActiveState").await?;
    let id: Vec<u8> = proxy.get_property("InvocationID").await.unwrap_or_default();
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();

    Ok(Some((active, hex)))
}
