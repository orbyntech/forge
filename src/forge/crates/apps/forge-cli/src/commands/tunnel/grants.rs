//! `forge tunnel grants`: standing tunnel grants.

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out;

use super::*;

pub(super) async fn grants(g: &Global, api: &mut Api, cmd: GrantsCmd) -> Result<()> {
    let base = "/api/v1/tunnel-grants";

    match cmd {
        GrantsCmd::List { all } => {
            let v = api.get(&format!("{base}{}", if all { "?all=true" } else { "" })).await?;
            let nodes = api.get("/api/v1/servers").await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            let mut rows = entries_of(v);

            for r in &mut rows {
                let tgt = r["target"].clone();
                let sid = tgt["server_id"].as_str().or(r["server_id"].as_str()).unwrap_or_default().to_owned();
                r["node"] = json!(if sid.is_empty() {
                    "any".to_owned()
                } else {
                    name_of(&nodes, &sid, r["server"].as_str().unwrap_or_default())
                });

                let ref_text = match tgt["kind"].as_str() {
                    Some("ssh") => "ssh".to_owned(),
                    Some("raw") => "raw port".to_owned(),
                    _ => target_text(&tgt),
                };

                r["target_text"] = json!(ref_text);
                r["ports_text"] = json!(match &tgt["ports"] {
                    Value::Array(p) if !p.is_empty() => {
                        p.iter().map(|x| x.to_string().trim_matches('"').to_owned()).collect::<Vec<_>>().join(",")
                    }
                    Value::String(x) => x.clone(),
                    _ => "*".to_owned(),
                });
                r["user_text"] = r["user"]
                    .as_str()
                    .or(r["username"].as_str())
                    .or(r["user_name"].as_str())
                    .or(r["user_id"].as_str())
                    .map_or(Value::Null, |u| json!(u));
                r["expires"] = json!(expiry_text(r).trim_start_matches("expires ").to_owned());

                if r["status"].is_null() {
                    r["status"] = json!(if r["revoked_at"].is_null() { "active" } else { "revoked" });
                }
            }

            out::result(g.output, &Value::Array(rows), Some(GRANT_COLS));
            Ok(())
        }
        GrantsCmd::Create { user, target: ta, lifetime, note } => {
            parse_lifetime(&lifetime)?;
            let users = api.get("/api/v1/users").await?;
            let u = crate::support::lookup::pick(
                &if users.is_array() { users } else { users["users"].clone() },
                &["username", "email"],
                "user",
                &user,
            )?;
            let r = resolve(g, api, &ta, Mode::Grant).await?;
            let mut body = json!({ "user_id": s(&u, "id"), "target": target_body(&r, &r.chosen) });
            lifetime_body(&mut body, &lifetime)?;

            if let Some(n) = note {
                body["note"] = json!(n);
            }

            let v = api.post(base, &body).await?;

            if !g.output.is_machine() {
                let who = u["username"].as_str().or(u["email"].as_str()).unwrap_or(&user);
                let on = if r.node_name.is_empty() { "every node".to_owned() } else { r.node_name.clone() };

                let ports = if r.chosen.is_empty() {
                    "every port".to_owned()
                } else {
                    format!("port {}", r.chosen.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))
                };

                crate::errln!("{who} may tunnel to {} on {on} ({ports}) · {}", r.label, expiry_text(&v));
            }

            out::result(g.output, &v, None);
            Ok(())
        }
        GrantsCmd::Revoke { id, yes } => {
            crate::support::confirm_delete(
                g,
                &crate::support::DeletePrompt {
                    what: &format!("Revoke tunnel grant {id}? Tunnels opened through it close"),
                    expected: &id,
                    yes,
                },
            )?;
            api.call(reqwest::Method::DELETE, &format!("{base}/{}", crate::support::lookup::enc(&id)), None).await?;
            out::result(g.output, &json!({ "revoked": id }), None);
            Ok(())
        }
    }
}
