//! Following a service's logs.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};

use super::*;

/// `forge services logs --follow`: one `follow` segment after another (each
/// about 50 s on the node), printing the live output and continuing from
/// the cursor each segment returns.
pub(crate) async fn follow_logs(g: &Global, api: &mut Api, path: &str, tail: u32) -> Result<()> {
    use std::io::Write as _;
    let mut cursor = String::new();
    let mut first = true;

    loop {
        let body = if first {
            json!({ "action": "follow", "cursor": cursor, "tail": tail.min(5000) })
        } else {
            json!({ "action": "follow", "cursor": cursor })
        };

        first = false;
        let seg = api.post(path, &body).await?;
        let job = seg["job_id"].as_str().unwrap_or_default().to_owned();
        if job.is_empty() {
            return Err(CliError::new(Exit::General, "the server did not start a follow segment"));
        }

        let mut printed = 0usize;

        loop {
            let live = api.get(&format!("/api/v1/jobs/{job}/live")).await.unwrap_or(Value::Null);
            if let Some(text) = live["output"].as_str()
                && text.len() > printed
            {
                crate::outp!("{}", text.get(printed..).unwrap_or_default());
                let _ = std::io::stdout().flush();
                printed = text.len();
            }

            let j = api.get(&format!("/api/v1/jobs/{job}")).await?;
            match j["status"].as_str().unwrap_or_default() {
                "succeeded" => {
                    let o = &j["state"]["output"];

                    // The final result is authoritative: print what the live view missed.
                    let all = log_text(o);
                    if all.len() > printed {
                        crate::outp!("{}", all.get(printed..).unwrap_or_default());
                        let _ = std::io::stdout().flush();
                    }

                    cursor = o["cursor"].as_str().unwrap_or(&cursor).to_owned();

                    break;
                }
                "failed" | "cancelled" => {
                    return Err(CliError::new(
                        Exit::JobFailed,
                        format!("following failed: {}", j["last_error"].as_str().unwrap_or("-")),
                    )
                    .with_code("action_failed"));
                }
                _ => tokio::time::sleep(Duration::from_secs(1)).await,
            }
        }

        if g.output.is_machine() {
            // Machine formats get one segment, then stop.
            return Ok(());
        }
    }
}
