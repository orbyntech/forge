//! Dispatching each subcommand.

use reqwest::Method;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{self};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm, confirm_delete};

use super::*;

pub async fn channels(g: &Global, server: &str, api: &mut Api, cmd: ChannelsCmd) -> Result<()> {
    match cmd {
        ChannelsCmd::List { workspace, paging } => {
            let v = api.get(&with_workspace(CHANNELS, workspace.as_deref())).await?;
            out::list_value(g.output, v, "", Some(CHANNEL_COLS), paging);
            Ok(())
        }
        ChannelsCmd::Show { channel } => {
            let c = resolve(api, CHANNELS, "notification channel", &channel).await?;
            out::result(g.output, &c, None);
            Ok(())
        }
        ChannelsCmd::Create { flags } => {
            // Checked before stdin or the server is touched.
            let complete = match flags.kind {
                Some(Kind::Email) => {
                    flags.email.smtp_host.is_some() && flags.email.from.is_some() && !flags.email.to.is_empty()
                }
                Some(_) => flags.url.is_some(),
                None => false,
            };

            if flags.name.is_none() || !complete {
                return Err(CliError::usage(NEW_CHANNEL_NEEDS));
            }

            let resolved = resolve_flags(api, &flags).await?;
            let body = channel_body(None, &flags, resolved)?;
            let v = api.post_json(CHANNELS, &body).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        ChannelsCmd::Update { channel, flags, yes } => {
            if !flags.any() {
                return Err(CliError::usage(NO_CHANNEL_CHANGE));
            }

            let cur = resolve(api, CHANNELS, "notification channel", &channel).await?;
            let resolved = resolve_flags(api, &flags).await?;
            let body = channel_body(Some(stored("channel", &cur)?), &flags, resolved)?;
            confirm(g, yes, &format!("Update notification channel {} on {server}?", name_of(&cur, &channel)))?;
            let path = format!("{CHANNELS}/{}", enc(id_of(&cur)));
            let v = api.put_json(&path, &body).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        ChannelsCmd::Delete { channel, yes } => {
            let cur = resolve(api, CHANNELS, "notification channel", &channel).await?;
            let (id, name) = (id_of(&cur), name_of(&cur, &channel));
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Delete notification channel {name} on {server}? Its delivery history stays."),
                    expected: name,
                    yes,
                },
            )?;
            api.call(Method::DELETE, &format!("{CHANNELS}/{}", enc(id)), None).await?;
            out::result(g.output, &json!({ "deleted": id, "name": name }), None);
            Ok(())
        }
        ChannelsCmd::Test { channel } => {
            let cur = resolve(api, CHANNELS, "notification channel", &channel).await?;
            let view = api.post(&format!("{CHANNELS}/{}/test", enc(id_of(&cur))), &json!({})).await?;
            let outcome = test_outcome(name_of(&cur, &channel), &view);

            // One document on stdout in machine formats: the delivery, or the error.
            if outcome.is_ok() || !g.output.is_machine() {
                show_delivery(g, &view);
            }

            outcome
        }
    }
}

pub async fn policies(g: &Global, server: &str, api: &mut Api, cmd: PoliciesCmd) -> Result<()> {
    match cmd {
        PoliciesCmd::List { workspace, paging } => {
            let v = api.get(&with_workspace(POLICIES, workspace.as_deref())).await?;
            let all = api.get(&with_workspace(CHANNELS, workspace.as_deref())).await?;
            let rows: Vec<Value> = v.as_array().into_iter().flatten().map(|p| policy_row(p, &all)).collect();
            out::list(g.output, rows, Some(POLICY_COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        PoliciesCmd::Show { policy } => {
            let p = resolve(api, POLICIES, "notification policy", &policy).await?;
            out::result(g.output, &p, None);
            Ok(())
        }
        PoliciesCmd::Create { flags } => {
            // Checked before the server is asked for anything.
            let mut check = policy_body(None, &flags, &flags.channels, &flags.scope_ids)?;
            let typed = People { channel: flags.email_channel.clone(), users: flags.email_users.clone() };
            apply_people(&mut check, &flags, &typed)?;
            let channels = channel_ids(api, &flags.channels).await?;
            let ids = scope_ids(api, &flags).await?;
            let people = people_ids(api, &flags).await?;
            let mut body = policy_body(None, &flags, &channels, &ids)?;
            apply_people(&mut body, &flags, &people)?;
            let v = api.post_json(POLICIES, &body).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        PoliciesCmd::Update { policy, flags, yes } => {
            if !flags.any() {
                return Err(CliError::usage(NO_POLICY_CHANGE));
            }

            let cur = resolve(api, POLICIES, "notification policy", &policy).await?;
            let channels = channel_ids(api, &flags.channels).await?;
            let ids = scope_ids(api, &flags).await?;
            let people = people_ids(api, &flags).await?;
            let mut body = policy_body(Some(stored("policy", &cur)?), &flags, &channels, &ids)?;
            apply_people(&mut body, &flags, &people)?;
            confirm(g, yes, &format!("Update notification policy {} on {server}?", name_of(&cur, &policy)))?;
            let path = format!("{POLICIES}/{}", enc(id_of(&cur)));
            let v = api.put_json(&path, &body).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
        PoliciesCmd::Delete { policy, yes } => {
            let cur = resolve(api, POLICIES, "notification policy", &policy).await?;
            let (id, name) = (id_of(&cur), name_of(&cur, &policy));
            let what =
                format!("Delete notification policy {name} on {server}? Deliveries already planned are still sent.");
            confirm_delete(g, &DeletePrompt { what: &what, expected: name, yes })?;
            api.call(Method::DELETE, &format!("{POLICIES}/{}", enc(id)), None).await?;
            out::result(g.output, &json!({ "deleted": id, "name": name }), None);
            Ok(())
        }
    }
}

pub async fn deliveries(g: &Global, api: &mut Api, cmd: DeliveriesCmd) -> Result<()> {
    match cmd {
        DeliveriesCmd::List { alarm, channel, status, workspace, paging } => {
            let page: out::Page = paging.into();

            // The server caps a request at 500 deliveries.
            let fetch = page.fetch().unwrap_or(500).min(500);
            let mut q = format!("{DELIVERIES}?limit={fetch}");

            if let Some(w) = workspace {
                q.push_str(&format!("&workspace={}", enc(&w)));
            }

            if let Some(a) = alarm {
                q.push_str(&format!("&alarm={}", enc(&a)));
            }

            if let Some(c) = channel {
                let ids = channel_ids(api, std::slice::from_ref(&c)).await?;
                q.push_str(&format!("&channel={}", enc(ids.first().map_or(c.as_str(), String::as_str))));
            }

            if let Some(s) = status {
                q.push_str(&format!("&status={}", s.as_str()));
            }

            let rows = crate::support::rows_of(api.get(&q).await?);
            let total = if rows.len() >= fetch { out::Total::AtLeast } else { out::Total::Rows };
            out::list(g.output, rows, Some(DELIVERY_COLS), page, total);
            Ok(())
        }
        DeliveriesCmd::Show { id } => {
            let view = api.get(&format!("{DELIVERIES}/{}", enc(&id))).await?;
            show_delivery(g, &view);
            Ok(())
        }
        DeliveriesCmd::Retry { id } => {
            let new =
                api.post(&format!("{DELIVERIES}/{}/retry", enc(&id)), &Value::Object(serde_json::Map::new())).await?;
            out::result(g.output, &new, Some(DELIVERY_COLS));
            Ok(())
        }
    }
}
