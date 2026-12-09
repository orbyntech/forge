//! Helpers the swarm commands share: printing and `--wait`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::container::WaitFlags;
use crate::support::wait_jobs;

pub(super) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

pub(super) async fn job_or_wait(g: &Global, api: &mut Api, v: Value, w: WaitFlags) -> Result<()> {
    match v["id"].as_str() {
        Some(id) if w.wait => {
            let jobs = wait_jobs(api, &[id.to_owned()], Duration::from_secs(w.timeout)).await?;
            show(g, &json!(jobs), None)
        }
        _ => show(g, &v, Some(&[("JOB", "/id"), ("KIND", "/kind"), ("STATUS", "/status")])),
    }
}
