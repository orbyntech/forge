//! Helpers the container commands share: printing, `--wait`, `key=value` flags and lookups.

use std::collections::BTreeMap;
use std::time::Duration;

use clap::Args;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{self, Col};
use crate::support::wait_jobs;

pub(crate) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

/// How long `--wait` waits for a job before giving up (the job keeps running).
#[derive(Args, Debug, Clone, Copy)]
pub struct WaitFlags {
    /// Wait for the job to finish (exit 10 when it fails).
    #[arg(long)]
    pub wait: bool,
    /// Seconds `--wait` waits.
    #[arg(long, default_value_t = 900, value_name = "SECONDS")]
    pub timeout: u64,
}

/// Prints `v`, or waits for the job it names and prints the finished job.
pub(crate) async fn job_or_wait(g: &Global, api: &mut Api, v: Value, w: WaitFlags) -> Result<()> {
    let id = v["id"].as_str().filter(|_| v.get("kind").is_some() && v.get("status").is_some());
    match id {
        Some(id) if w.wait => {
            let jobs = wait_jobs(api, &[id.to_owned()], Duration::from_secs(w.timeout)).await?;
            show(g, &json!(jobs), None)
        }
        _ => show(g, &v, None),
    }
}

/// `key=value` pairs from repeated flags.
pub(crate) fn pairs(items: &[String], what: &str) -> Result<BTreeMap<String, String>> {
    items
        .iter()
        .map(|s| {
            s.split_once('=')
                .filter(|(k, _)| !k.trim().is_empty())
                .map(|(k, v)| (k.trim().to_owned(), v.to_owned()))
                .ok_or_else(|| CliError::usage(format!("{what}: `{s}` is not KEY=VALUE")))
        })
        .collect()
}

pub(crate) fn read_secret(stdin: bool) -> Result<Option<String>> {
    if !stdin {
        return Ok(None);
    }

    let mut s = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)?;
    let s = s.trim_end_matches(['\n', '\r']).to_owned();
    if s.is_empty() {
        return Err(CliError::usage("--secret-stdin: stdin was empty"));
    }

    Ok(Some(s))
}

/// The item's name for a question about it: `key` when the person gave an id
/// the list does not name.
pub(crate) async fn name_of(api: &mut Api, path: &str, id: &str, key: &str) -> Result<String> {
    let all = api.get(path).await?;
    let hit = all.as_array().into_iter().flatten().find(|r| r["id"] == id);

    Ok(hit.and_then(|r| r["name"].as_str()).unwrap_or(key).to_owned())
}

pub(crate) async fn by_name(api: &mut Api, path: &str, what: &str, key: &str) -> Result<String> {
    if crate::support::lookup::looks_like_id(key) {
        return Ok(key.to_owned());
    }

    let all = api.get(path).await?;
    let hits: Vec<&Value> = all.as_array().into_iter().flatten().filter(|r| r["name"] == key).collect();
    match hits.as_slice() {
        [one] => Ok(one["id"].as_str().unwrap_or_default().to_owned()),
        [] => Err(CliError::usage(format!("no {what} named `{key}`")).with_code("not_found")),
        _ => Err(CliError::usage(format!("several {what}s are named `{key}`: use the id")).with_code("ambiguous")),
    }
}
