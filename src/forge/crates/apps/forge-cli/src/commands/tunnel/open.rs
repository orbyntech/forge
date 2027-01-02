//! `forge tunnel open`: picking local ports, registering the tunnel and listening.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::support::ws_connect;
use crate::{Global, Target, ctx};

use super::*;

/// Local port for a target: `-l`, the remembered one, or a free one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Given(u16),
    Remembered(u16),
    Fresh,
}

pub(super) fn remembered(t: &Target, key: &str) -> Option<u16> {
    let name = t.context.as_deref()?;
    ctx::Config::load().ok()?.contexts.get(name)?.tunnel_ports.get(key).copied()
}

fn remember(t: &Target, key: &str, port: u16) {
    let Some(name) = t.context.clone() else { return };
    let key = key.to_owned();
    let _ = ctx::Config::update(|cfg| {
        if let Some(c) = cfg.contexts.get_mut(&name) {
            c.tunnel_ports.insert(key, port);
        }

        Ok(())
    });
}

/// A client hint for a database port, when the engine is recognisable.
pub(super) fn db_hint(r: &Resolved, port: u16, local: SocketAddr) -> Option<String> {
    let text = format!("{} {} {}", r.reference, r.label, r.role_of(port).unwrap_or_default()).to_ascii_lowercase();
    let host = local.ip();
    let lp = local.port();

    let hint = if text.contains("postgres") || text.contains("-pg") || text.contains("pgsql") || port == 5432 {
        format!("psql -h {host} -p {lp} -U postgres")
    } else if text.contains("mysql") || text.contains("mariadb") || port == 3306 {
        format!("mysql -h {host} -P {lp} -u root -p")
    } else if text.contains("redis") || text.contains("valkey") || port == 6379 {
        format!("redis-cli -h {host} -p {lp}")
    } else if text.contains("mssql") || text.contains("sqlserver") || text.contains("sql-server") || port == 1433 {
        format!("sqlcmd -S tcp:{host},{lp} -U sa")
    } else if text.contains("mongo") || port == 27017 {
        format!("mongosh mongodb://{host}:{lp}")
    } else {
        return None;
    };

    Some(hint)
}

/// The local side as a person types it: `http://127.0.0.1:18080` for an
/// http port, the bare address otherwise.
pub(super) fn local_text(role: Option<&str>, local: SocketAddr) -> String {
    match role {
        Some("http") | Some("web") | Some("ui") => format!("http://{local}"),
        Some("https") => format!("https://{local}"),
        _ => local.to_string(),
    }
}

/// One open tunnel being held.
pub(super) struct Held {
    pub(super) id: String,
    pub(super) listener: TcpListener,
    pub(super) control: crate::support::Ws,
    pub(super) direct: bool,
}

/// How `open` listens and connects.
#[derive(Debug, Clone)]
pub(super) struct How {
    pub(super) local_port: Option<u16>,
    pub(super) bind: IpAddr,
    pub(super) allow_remote_bind: bool,
    pub(super) direct: bool,
    /// Why, for the audit log; needed for a raw port.
    pub(super) reason: Option<String>,
}

/// The reason to send: the given one, or for a raw port the one typed now.
fn reason_for(kind: &str, given: Option<String>, non_interactive: bool) -> Result<Option<String>> {
    use std::io::{BufRead, IsTerminal, Write};

    let given = given.map(|r| r.trim().to_owned()).filter(|r| !r.is_empty());

    if given.is_some() || kind != "raw" {
        return Ok(given);
    }

    let missing = || CliError::usage("a raw port needs --reason \"<why>\"; it goes into the audit log");

    if non_interactive || !std::io::stdin().is_terminal() {
        return Err(missing());
    }

    crate::errp!("Why do you need this port? (for the audit log): ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;

    Some(line.trim().to_owned()).filter(|l| !l.is_empty()).map(Some).ok_or_else(missing)
}

pub(super) async fn open(
    g: &Global,
    t: Target,
    mut api: Api,
    ta: &TargetArgs,
    all: bool,
    how: How,
    lifetime: &str,
) -> Result<()> {
    let How { local_port, bind, allow_remote_bind, direct, reason } = how;
    if !bind.is_loopback() {
        if !allow_remote_bind {
            return Err(CliError::usage(format!(
                "--bind {bind} lets other machines use the tunnel; add --allow-remote-bind if that is what you want"
            )));
        }

        crate::errln!("warning: listening on {bind}: anyone who can reach this address can use the tunnel");
    }

    parse_lifetime(lifetime)?;
    let r = resolve(g, &mut api, ta, Mode::Open { all }).await?;
    if local_port.is_some() && r.chosen.len() > 1 {
        return Err(CliError::usage("--local-port fits one tunnel; drop it with --all, or pick one port with --port"));
    }

    let Some(node_id) = r.node_id.clone() else {
        return Err(CliError::new(Exit::General, "the catalogue named no node for this service"));
    };

    let reason = reason_for(&r.kind, reason, g.non_interactive)?;
    let human = !g.output.is_machine();

    if human {
        let ports: Vec<String> = r.ports.iter().map(|p| p.port.to_string()).collect();

        match r.kind.as_str() {
            "ssh" => crate::errln!("{} · SSH on {}", r.label, ports.join(", ")),
            "raw" => crate::errln!("{} · port {} (raw)", r.label, ports.join(", ")),
            _ => crate::errln!("{} runs on {} · listens on {}", r.label, r.nodes.join(", "), ports.join(", ")),
        }
    }

    let token = api.access_token().await?.ok_or_else(|| CliError::auth("not signed in"))?;
    let user = t.context.as_deref().and_then(|n| ctx::Config::load().ok()?.contexts.get(n)?.user.clone());
    let mut held = Vec::new();
    let mut machine = Vec::new();

    for port in r.chosen.clone() {
        let key = format!("{}:{}@{}:{port}", r.kind, r.key_target, r.node_name);
        let pick = match (local_port, remembered(&t, &key)) {
            (Some(p), _) => Pick::Given(p),
            (None, Some(p)) => Pick::Remembered(p),
            (None, None) => Pick::Fresh,
        };

        // Listen first: a busy local port fails before anything opens remotely.
        let (listener, pick) = match pick {
            Pick::Given(p) => (bind_local(SocketAddr::new(bind, p)).await?, pick),
            Pick::Remembered(p) => match bind_local(SocketAddr::new(bind, p)).await {
                Ok(l) => (l, pick),
                Err(_) => {
                    crate::errln!("remembered local port {p} is busy; picking another");
                    (bind_local(SocketAddr::new(bind, 0)).await?, Pick::Fresh)
                }
            },
            Pick::Fresh => (bind_local(SocketAddr::new(bind, 0)).await?, Pick::Fresh),
        };

        let local = listener.local_addr().map_err(|e| CliError::new(Exit::General, e.to_string()))?;
        let mut body = json!({ "target": target_body(&r, &[port]), "bind": local.to_string(), "direct": direct });
        lifetime_body(&mut body, lifetime)?;

        // Only when there is one: older servers refuse unknown fields.
        if let Some(why) = &reason {
            body["reason"] = why.as_str().into();
        }

        let tunnel = api.post("/api/v1/tunnels", &body).await?;
        let id = s(&tunnel, "id").to_owned();
        if id.is_empty() {
            return Err(CliError::new(Exit::General, "the server opened a tunnel without an id; update the CLI"));
        }

        let role = tunnel["role"].as_str().map(str::to_owned).or_else(|| r.role_of(port).map(str::to_owned));
        let remote_port = tunnel["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(port);
        let node_name = tunnel["server"].as_str().filter(|x| !x.is_empty()).unwrap_or(&r.node_name).to_owned();
        let control = ws_connect(&t, &token, &format!("/api/v1/tunnels/{id}/control")).await?;

        if matches!(pick, Pick::Fresh) {
            remember(&t, &key, local.port());
        }

        let shown = local_text(role.as_deref(), local);

        if human {
            let mem = if matches!(pick, Pick::Remembered(_)) { " (remembered)" } else { "" };
            let via = if direct { "direct SSH, " } else { "" };
            crate::errln!(
                "→ {node_name}:{remote_port}  →  {shown}{mem}   ({via}{}, Ctrl-C to close)",
                expiry_text(&tunnel)
            );

            if r.kind == "ssh" {
                crate::errln!("  ssh -p {} {}@{}", local.port(), user.as_deref().unwrap_or("<user>"), local.ip());
            } else if r.kind == "package"
                && let Some(h) = db_hint(&r, port, local)
            {
                crate::errln!("  {h}");
            }
        }

        machine.push(json!({
            "id": id, "local": local.to_string(), "url": shown, "node": node_name, "server_id": node_id,
            "port": remote_port, "role": role, "target": target_body(&r, &[port]),
            "expires_at": tunnel["expires_at"], "remembered": matches!(pick, Pick::Remembered(_)),
            "direct": direct,
        }));
        held.push(Held { id, listener, control, direct });
    }

    if !human {
        let v = if machine.len() == 1 { machine.remove(0) } else { Value::Array(machine) };
        out::result(g.output, &v, None);
    }

    let api = Arc::new(Mutex::new(api));
    let runs = held.into_iter().map(|h| hold(t.clone(), api.clone(), token.clone(), h));
    futures::future::join_all(runs).await;

    Ok(())
}

async fn bind_local(addr: SocketAddr) -> Result<TcpListener> {
    TcpListener::bind(addr).await.map_err(|e| CliError::new(Exit::General, format!("cannot listen on {addr}: {e}")))
}
