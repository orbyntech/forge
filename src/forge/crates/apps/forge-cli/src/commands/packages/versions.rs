//! `forge packages versions`, and what people decide about an update:
//! `skip`, `remind`, `rollback`.

use std::fmt::Write as _;
use std::time::Duration;

use forge_api_types::package::{NoticeChange, RefreshVersionsRequest};
use reqwest::Method;
use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::*;
use crate::support::resolve::response_id;
use crate::{Global, support};

/// How long `--refresh` waits for the nodes; their lists arrive later too.
const REFRESH_WAIT: Duration = Duration::from_secs(180);
const POLL_EVERY: Duration = Duration::from_secs(2);
/// The API's largest page, and how many the command reads.
const PAGE: usize = 200;
const MAX_VERSIONS: usize = 2_000;

/// `forge packages versions <package>`.
#[derive(clap::Args, Debug)]
pub struct VersionsArgs {
    /// Package id from the catalog, such as `postgresql`.
    package: String,
    /// Only versions of this text or release line, such as `17.`.
    #[arg(long)]
    search: Option<String>,
    /// Only what this node offers (id, hostname or display name); repeat for more.
    #[arg(long = "node", value_name = "NODE")]
    nodes: Vec<String>,
    /// Also previews, betas and release candidates.
    #[arg(long)]
    prerelease: bool,
    /// Ask the nodes, or the image's registry, again first.
    #[arg(long)]
    refresh: bool,
    #[command(flatten)]
    paging: out::Paging,
}

const VERSION_COLS: &[Col] = &[
    ("VERSION", "/version"),
    ("CHANNEL", "/channel"),
    ("LINE", "/line"),
    ("RELEASED", "/released_at"),
    ("EOL", "/eol"),
    ("NOTES", "/notes"),
];

/// The badges of one version, in words.
fn notes(v: &Value) -> String {
    let is = |k: &str| v[k].as_bool() == Some(true);

    [
        ("recommended", "recommended"),
        ("latest", "latest"),
        ("lts", "LTS"),
        ("prerelease", "pre-release"),
        ("end_of_life", "end of life"),
    ]
    .iter()
    .filter(|(k, _)| is(k))
    .map(|(_, w)| *w)
    .collect::<Vec<_>>()
    .join(", ")
}

/// `checked 3 h ago`, or that nothing was read yet.
fn age(checked_at: Option<i64>, now: i64) -> String {
    let Some(at) = checked_at else { return "not read yet: run again with --refresh".to_owned() };
    let minutes = (now - at).max(0) / 60_000;

    match minutes {
        0 => "checked just now".to_owned(),
        m if m < 60 => format!("checked {m} min ago"),
        m if m < 48 * 60 => format!("checked {} h ago", m / 60),
        m => format!("checked {} days ago", m / (24 * 60)),
    }
}

fn query(args: &VersionsArgs, nodes: &[String], offset: usize) -> String {
    let mut q = format!("limit={PAGE}&offset={offset}&prerelease={}", args.prerelease);

    if let Some(s) = &args.search {
        let _ = write!(q, "&q={}", enc(s));
    }

    if !nodes.is_empty() {
        let _ = write!(q, "&nodes={}", nodes.join(","));
    }

    format!("/api/v1/packages/{}/versions?{q}", enc(&args.package))
}

/// What changes when a list was read again: each source's time and error.
fn reads(list: &Value) -> Vec<(Value, Value)> {
    let one = |v: &Value| (v["checked_at"].clone(), v["error"].clone());
    let nodes = list["nodes"].as_array().into_iter().flatten().map(one);

    std::iter::once(one(list)).chain(nodes).collect()
}

async fn refresh(api: &mut Api, args: &VersionsArgs, nodes: &[String]) -> Result<()> {
    let before = reads(&api.get(&query(args, nodes, 0)).await?);
    let server_ids = nodes.iter().map(|id| response_id(id)).collect::<Result<Vec<_>>>()?;
    let body = serde_json::to_value(RefreshVersionsRequest { server_ids })?;
    let r = api.post(&format!("/api/v1/packages/{}/versions/refresh", enc(&args.package)), &body).await?;
    let count = |k: &str| r[k].as_u64().unwrap_or(0);

    if count("skipped") > 0 {
        eprintln!("{} node(s) not asked: offline, or their agent is too old", count("skipped"));
    }

    if count("started") == 0 {
        if count("fresh") > 0 {
            eprintln!("read less than five minutes ago; not read again");
        }

        return Ok(());
    }

    // The nodes answer one by one; wait until as many did as were asked.
    let wanted = usize::try_from(count("started")).unwrap_or(usize::MAX);
    let answers = async {
        loop {
            let now = reads(&api.get(&query(args, nodes, 0)).await?);
            let answered = now.iter().skip(1).zip(before.iter().skip(1)).filter(|(a, b)| a != b).count();

            // An image has one source, the registry: the refresh waited for it.
            if answered >= wanted || now.len() == 1 || now[0] != before[0] && answered == 0 {
                return Ok(());
            }

            tokio::time::sleep(POLL_EVERY).await;
        }
    };

    tokio::time::timeout(REFRESH_WAIT, answers).await.unwrap_or_else(|_| {
        eprintln!("some nodes have not answered yet; showing what is there");

        Ok(())
    })
}

pub(super) async fn versions(g: &Global, api: &mut Api, args: VersionsArgs) -> Result<()> {
    let mut nodes = Vec::new();

    for n in &args.nodes {
        nodes.push(node_id(api, n).await?);
    }

    if args.refresh {
        refresh(api, &args, &nodes).await?;
    }

    let mut list = api.get(&query(&args, &nodes, 0)).await?;
    let mut rows = support::rows_of(list["versions"].take());
    let total = list["total"].as_u64().and_then(|t| usize::try_from(t).ok()).unwrap_or(0).min(MAX_VERSIONS);

    while rows.len() < total {
        let page = support::rows_of(api.get(&query(&args, &nodes, rows.len())).await?["versions"].take());

        if page.is_empty() {
            break;
        }

        rows.extend(page);
    }

    if !g.output.is_machine() {
        for r in &mut rows {
            r["notes"] = Value::from(notes(r));
        }

        let now = crate::api::now_ms();
        let source =
            list["image"].as_str().map_or_else(|| "the nodes' repositories".to_owned(), |i| format!("tags of {i}"));
        eprintln!("{source}, {}", age(list["checked_at"].as_i64(), now));

        if let Some(e) = list["error"].as_str() {
            eprintln!("the last try failed, this list is old: {e}");
        }
    }

    out::list(g.output, rows, Some(VERSION_COLS), args.paging.into(), out::Total::Rows);

    Ok(())
}

/// The update offered to an installation now, from `package-updates`.
pub(super) async fn candidate(api: &mut Api, installation: &str) -> Result<Option<String>> {
    let ups = api.get("/api/v1/package-updates").await?;
    let row = ups.as_array().into_iter().flatten().find(|u| u["installation_id"].as_str() == Some(installation));

    Ok(row.and_then(|u| u["candidate"].as_str()).filter(|c| !c.is_empty()).map(str::to_owned))
}

pub(super) async fn notice(api: &mut Api, installation: &str, change: NoticeChange) -> Result<Value> {
    let path = format!("/api/v1/installations/{}/update-notice", enc(installation));

    api.call(Method::PUT, &path, Some(&serde_json::to_value(change)?)).await
}

pub(super) async fn rollback(api: &mut Api, installation: &str) -> Result<Value> {
    api.post(&format!("/api/v1/installations/{}/rollback", enc(installation)), &Value::Object(serde_json::Map::new()))
        .await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_age_of_a_list_is_told_in_words() {
        let now = 10 * 24 * 3_600_000;
        assert_eq!(age(Some(now), now), "checked just now");
        assert_eq!(age(Some(now - 3 * 3_600_000), now), "checked 3 h ago");
        assert_eq!(age(Some(now - 4 * 24 * 3_600_000), now), "checked 4 days ago");
        assert!(age(None, now).contains("--refresh"));
    }

    #[test]
    fn badges_become_words() {
        let v = json!({ "latest": true, "recommended": false, "lts": true, "end_of_life": false });
        assert_eq!(notes(&v), "latest, LTS");
    }
}
