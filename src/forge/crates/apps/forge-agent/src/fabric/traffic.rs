//! What went through this edge in the last minute, from the traffic log that
//! Forge's endpoints write.
//!
//! Nginx's logs are not for everybody: on most systems only root and the
//! `adm` group read them, and the agent is neither. It asks the helper, which
//! reads this one file and answers with sums, never with lines of the log.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use forge_catalog::ingress::{SiteTraffic, TRAFFIC_LOG, traffic};
use forge_core::{Clock, SystemClock};

use super::error::{FabricError, FabricResult};
use crate::error::{AgentError, AgentResult};
use crate::helper::HelperRequest;

/// Traffic per endpoint, by its first domain.
pub type EdgeTraffic = BTreeMap<String, SiteTraffic>;

const WINDOW_SECS: f64 = 60.0;
/// Most of the log that is read, from its end.
const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// A log nobody wrote to for this long is not read.
const IDLE: Duration = Duration::from_secs(600);
/// A heartbeat waits for the answer, so it has to come soon.
const ASK: Duration = Duration::from_secs(5);

/// The sums of the last minute; empty when nothing was logged and `None` when
/// this node is not an edge. Blocks: call it off the async threads.
pub fn read() -> FabricResult<Option<EdgeTraffic>> {
    read_at(Path::new(TRAFFIC_LOG))
}

fn read_at(log: &Path) -> FabricResult<Option<EdgeTraffic>> {
    let failed = |e| FabricError::file(log.display().to_string(), e);

    let mut file = match std::fs::File::open(log) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e)),
    };

    let meta = file.metadata().map_err(failed)?;

    if idle(&meta) {
        return Ok(Some(EdgeTraffic::new()));
    }

    let len = meta.len();
    file.seek(SeekFrom::Start(len.saturating_sub(MAX_BYTES))).map_err(failed)?;
    let mut buf = Vec::new();
    file.take(MAX_BYTES).read_to_end(&mut buf).map_err(failed)?;
    let text = String::from_utf8_lossy(&buf);

    // Skip a partial first line when the read started mid-file.
    let text = if len > MAX_BYTES { text.split_once('\n').map_or("", |(_, rest)| rest) } else { &text };
    let now = Duration::from_millis(SystemClock.now().0.try_into().unwrap_or(0)).as_secs_f64();

    Ok(Some(traffic(text, now, WINDOW_SECS)))
}

/// Whether nothing was logged for [`IDLE`].
fn idle(meta: &std::fs::Metadata) -> bool {
    meta.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > IDLE)
}

/// What the agent reports with its metrics, read by the helper. The helper is
/// only asked on an edge that is in use.
pub async fn last_minute() -> AgentResult<EdgeTraffic> {
    // The folder lets everybody look a file up, also where the log itself is
    // not readable. Where it does not, the helper knows.
    match tokio::fs::metadata(TRAFFIC_LOG).await {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(EdgeTraffic::new()),
        Ok(meta) if idle(&meta) => return Ok(EdgeTraffic::new()),
        _ => {}
    }

    let r = crate::helper::call(&HelperRequest::EdgeTraffic {}, ASK).await;

    match (r.ok, r.data) {
        (true, Some(data)) => Ok(serde_json::from_value::<Option<EdgeTraffic>>(data)?.unwrap_or_default()),
        _ => Err(AgentError::failed(r.error.unwrap_or_else(|| "the helper gave no answer".to_owned()))),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn line(at: f64) -> String {
        format!("{at:.3} shop.example.com 192.0.2.10:8080 100 2000 110 1990 us=200 rt=0.012\n")
    }

    #[test]
    fn the_end_of_the_log_is_summed() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("traffic.log");
        assert!(read_at(&log).unwrap().is_none(), "not an edge");

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
        std::fs::write(&log, format!("{}{}{}", line(now - 300.0), line(now - 2.0), line(now - 1.0))).unwrap();
        let seen = read_at(&log).unwrap().unwrap();
        assert_eq!(seen["shop.example.com"].requests, 2, "an older line does not count");

        let old = SystemTime::now() - IDLE - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&log).unwrap().set_modified(old).unwrap();
        assert!(read_at(&log).unwrap().unwrap().is_empty(), "idle");
    }

    /// A log that cannot be read is an error, not an edge without traffic.
    #[test]
    fn a_log_that_cannot_be_read_is_reported() {
        let dir = tempfile::tempdir().unwrap();

        // A folder in its place cannot be read as a file on any system.
        let log = dir.path().join("traffic.log");
        std::fs::create_dir(&log).unwrap();
        let e = read_at(&log).unwrap_err().to_string();
        assert!(e.contains("traffic.log"), "{e}");
    }
}
