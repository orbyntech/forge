//! Subcommands that read or change server settings.

use std::io::BufRead;

use forge_server::{ServerConfig, Services};

use super::args::*;

/// `forge-server allowed-hosts get|set|clear`.
pub(crate) async fn allowed_hosts(config: ServerConfig, action: HostsAction) -> anyhow::Result<()> {
    use forge_server::api::server_settings::{AUDIT_ALLOWED_HOSTS_CLEAR, AUDIT_ALLOWED_HOSTS_UPDATE};
    let state = Services::build(config).await?;
    let hosts = &state.allowed_hosts;

    let (audit, value) = match action {
        HostsAction::Get => {
            println!("{}", hosts.list().join(" "));
            return Ok(());
        }
        HostsAction::Set { hosts: list } => {
            forge_core::allowed_hosts::parse_list(&list).map_err(|e| anyhow::anyhow!("{e}"))?;
            (AUDIT_ALLOWED_HOSTS_UPDATE, Some(list))
        }
        HostsAction::Clear => (AUDIT_ALLOWED_HOSTS_CLEAR, None),
    };

    let from = hosts.list();
    forge_server::allowed_hosts::save(&state.store, hosts, value.as_deref(), state.clock.now())
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let to = hosts.list();
    state.audit_system(audit, serde_json::json!({ "from": from, "to": to, "via": "forge-server allowed-hosts" })).await;
    println!(
        "Allowed hosts: {}. Restart forge-server to apply it to a running server: systemctl restart forge-server",
        to.join(" ")
    );

    Ok(())
}

/// `forge-server agent-key show|list|rotate [--now]` (D-167).
pub(crate) async fn agent_key(config: ServerConfig, cmd: AgentKeyCmd) -> anyhow::Result<()> {
    use forge_nodes::agent_keys::{
        AUDIT_KEY_REVOKE, AUDIT_KEY_ROTATE, AUDIT_KEY_ROTATE_REQUEST, LABEL_CURRENT, LABEL_NEXT, RotateMode,
    };
    let state = Services::build(config).await?;
    let keys = &state.agent_keys;
    let now = state.clock.now();
    let fp = |s: &str| format!("{}{s}", forge_pki::server_key::FINGERPRINT_PREFIX);

    match cmd {
        AgentKeyCmd::Show => {
            for k in keys.keys().iter().filter(|k| k.label == LABEL_CURRENT || k.label == LABEL_NEXT) {
                println!("{:<8} {}", k.label, fp(&k.sha256));
            }

            println!("rotation {}", serde_json::to_string(&keys.rotation_status(now))?);
        }
        AgentKeyCmd::List => {
            let list = keys.keys();

            for k in &list {
                println!("{:<8} {}  created {}", k.label, fp(&k.sha256), k.created_at.0);
            }

            println!();

            for (server, ack) in keys.acknowledgements() {
                let has: Vec<&str> = list.iter().filter(|k| ack.keys.contains(&k.sha256)).map(|k| k.label).collect();
                println!(
                    "{server}  pins {}  since {}",
                    if has.is_empty() { "none of these".to_owned() } else { has.join(", ") },
                    ack.since_ms
                );
            }
        }
        AgentKeyCmd::Rotate { now: at_once, revoke, fresh } => {
            let mode = match (at_once, revoke, fresh) {
                (true, true, true) => RotateMode::NowFresh,
                (true, true, false) => RotateMode::NowRevoke,
                (true, false, _) => RotateMode::Now,
                (false, ..) => RotateMode::WhenReady,
            };

            let next = keys.keys().into_iter().find(|k| k.label == LABEL_NEXT).map(|k| k.sha256).unwrap_or_default();
            let (online, acknowledged) = keys.ack_counts(&next, now);

            match keys.rotate(now, mode).await? {
                Some(r) => {
                    let action = if r.revoked.is_empty() { AUDIT_KEY_ROTATE } else { AUDIT_KEY_REVOKE };
                    state.audit_system(action, serde_json::json!(r)).await;

                    for k in &r.revoked {
                        println!("Revoked {}: agents unpin it at their next heartbeat.", fp(k));
                    }

                    if r.fresh {
                        println!(
                            "New keys, never announced: no agent has them. On every node run, as root:\n  forge-agent pins add {}\n  forge-agent pins add {} --label analytics\nor 'forge-agent pins fetch' and compare the key with {}.",
                            r.to,
                            r.worker,
                            fp(&r.to)
                        );
                        return Ok(());
                    }

                    println!(
                        "Switched to {} ({acknowledged} of {online} agents that pin had it). A running server serves it within a minute. Agents without it: run 'forge-agent pins add {}' on them.",
                        fp(&r.to),
                        r.to
                    );
                }
                None => {
                    state
                        .audit_system(
                            AUDIT_KEY_ROTATE_REQUEST,
                            serde_json::json!({ "next": next, "online": online, "acknowledged": acknowledged }),
                        )
                        .await;
                    println!(
                        "Rotation requested: Forge switches to {} once the grace period has passed and every online agent has it ({acknowledged} of {online} now).",
                        fp(&next)
                    );
                }
            }
        }
    }

    Ok(())
}

/// `forge-server public-address get|set|clear`.
/// `forge-server system-email get|set|clear|test`.
pub(crate) async fn system_email(config: ServerConfig, action: SystemEmailAction) -> anyhow::Result<()> {
    use forge_alerts::notify::SendOutcome;
    use forge_alerts::notify::direct::{DirectMail, accepted};
    use forge_core::mail::mail_plain;
    use forge_identity::system_email::{AUDIT_CLEAR, AUDIT_TEST, AUDIT_UPDATE, SystemEmailInput};

    let state = Services::build(config).await?;
    let mail = &state.admin.system_email;

    match action {
        SystemEmailAction::Get => {
            let v = mail.view().await?;

            match (&v.smtp_host, v.smtp_port, &v.tls, &v.from) {
                (Some(host), Some(port), Some(tls), Some(from)) => {
                    let user = v.username.as_deref().unwrap_or("none");
                    println!("{host}:{port} ({tls}), user {user}, from {from}");
                }
                _ => println!("not set: Forge sends no account mail"),
            }
        }
        SystemEmailAction::Set { host, port, tls, username, password_stdin, from, subject_prefix } => {
            let tls = serde_json::from_value(serde_json::json!(tls))
                .map_err(|_| anyhow::anyhow!("--tls: starttls, tls or none"))?;

            let password = if password_stdin {
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line)?;
                Some(line.trim_end_matches(['\r', '\n']).to_owned())
            } else {
                None
            };

            let input =
                SystemEmailInput { smtp_host: host, smtp_port: port, tls, username, password, from, subject_prefix };
            mail.set(&input, state.clock.now()).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let v = mail.view().await?;
            let details = serde_json::json!({
                "smtp_host": v.smtp_host,
                "smtp_port": v.smtp_port,
                "tls": v.tls,
                "username_set": v.username.is_some(),
                "password_changed": password_stdin,
                "via": "forge-server system-email",
            });
            state.audit_system(AUDIT_UPDATE, details).await;
            println!("System email set. Check it with: forge-server system-email test --to <address>");
        }
        SystemEmailAction::Clear => {
            mail.clear().await?;
            state.audit_system(AUDIT_CLEAR, serde_json::json!({ "via": "forge-server system-email" })).await;
            println!("System email cleared: Forge sends no account mail.");
        }
        SystemEmailAction::Test { to } => {
            let name = mail_plain(&mail.brand().name);
            let m = DirectMail {
                to: to.clone(),
                subject: format!("[TEST] System email from {name}"),
                body: format!("This is a test of the system email of {name}, sent from the server host.\n"),
                action: None,
            };
            let outcome = mail.send(&m).await.map_err(|e| anyhow::anyhow!("{e}"))?;
            let sent = accepted(outcome);

            let result = match outcome {
                SendOutcome::Smtp(code) | SendOutcome::Status(code) => format!("smtp:{code}"),
                SendOutcome::Failed(class) => class.as_str().to_owned(),
            };

            let details = serde_json::json!({ "sent": sent, "result": result, "via": "forge-server system-email" });
            state.audit_system(AUDIT_TEST, details).await;

            if !sent {
                anyhow::bail!("not sent to {to}: {result}");
            }

            println!("sent to {to} ({result})");
        }
    }

    Ok(())
}

pub(crate) async fn public_address(config: ServerConfig, action: AddressAction) -> anyhow::Result<()> {
    use forge_server::api::server_settings::{AUDIT_PUBLIC_ADDRESS_CLEAR, AUDIT_PUBLIC_ADDRESS_UPDATE};
    let state = Services::build(config).await?;
    let addr = &state.public_address;

    let (audit, value) = match action {
        AddressAction::Get => {
            let configured = Some(addr.configured()).filter(|c| !c.is_empty()).unwrap_or("not set");

            match (addr.runtime(), addr.last_admin()) {
                (Some(v), _) => println!("{v} (setting; public_url in forge.toml: {configured})"),
                (None, _) if configured != "not set" => println!("{configured} (public_url in forge.toml; no setting)"),
                (None, Some(last)) => println!("{last} (not pinned: the address an administrator last signed in on)"),
                (None, None) => println!("not pinned, and no administrator has signed in yet"),
            }

            return Ok(());
        }
        AddressAction::Set { url } => {
            forge_server::public_address::validate(&url).map_err(|e| anyhow::anyhow!("{url}: {e}"))?;
            (AUDIT_PUBLIC_ADDRESS_UPDATE, Some(url))
        }
        AddressAction::Clear => (AUDIT_PUBLIC_ADDRESS_CLEAR, None),
    };

    let from = addr.get();
    forge_server::public_address::save(&state.store, addr, value.as_deref(), state.clock.now())
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let to = addr.get();
    state
        .audit_system(audit, serde_json::json!({ "from": from, "to": to, "via": "forge-server public-address" }))
        .await;
    println!(
        "Links now use {to}. Restart forge-server to apply it to a running server: systemctl restart forge-server"
    );

    Ok(())
}
