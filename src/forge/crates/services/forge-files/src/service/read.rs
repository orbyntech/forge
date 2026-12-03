//! Ranged reads for downloads.

use forge_core::ServerId;
use forge_core::files::{FileOp, FilePath, RootSpec};
use serde_json::{Value, json};

use crate::{Actor, Audit, FileError, FileResult, FileService, b64, decode_b64};

impl FileService {
    /// A read of up to `API_TRANSFER_BYTES` (issue #15): one node read, or
    /// the first through [`Self::run`] (audited as before, its version pins
    /// the rest) and the others together in one round trip. The answer has
    /// the shape of a single read.
    #[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
    pub async fn read_range(
        &self,
        actor: &Actor,
        server_id: ServerId,
        root_id: &str,
        path: FilePath,
        offset: u64,
        length: u32,
        version: Option<String>,
        audit: Audit,
    ) -> FileResult<Value> {
        let piece = forge_core::files::MAX_READ_BYTES;
        let max = u32::try_from(forge_core::files::API_TRANSFER_BYTES).unwrap_or(piece);
        if length == 0 || length > max {
            return Err(FileError::Invalid(format!("length must be between 1 and {max}")));
        }

        let read = |offset: u64, length: u32, version: Option<String>| FileOp::Read {
            root: RootSpec::Node,
            path: path.clone(),
            offset,
            length,
            version,
        };
        let mut first = self.run(actor, server_id, root_id, read(offset, length.min(piece), version), audit).await?;
        if length <= piece || first["eof"] == true {
            return Ok(first);
        }

        let mut data = decode_b64(&first)?;
        if data.len() < piece as usize {
            return Ok(first);
        }

        let version = first["version"].as_str().map(str::to_owned);
        let mut ops = Vec::new();
        let mut at = offset + u64::from(piece);
        let end = offset + u64::from(length);

        while at < end {
            let n = u32::try_from((end - at).min(u64::from(piece))).unwrap_or(piece);
            ops.push(read(at, n, version.clone()));
            at += u64::from(n);
        }

        let mut eof = false;

        for r in self.run_many(actor, server_id, root_id, ops).await {
            let v = r?;
            let more = decode_b64(&v)?;
            let short = more.len() < piece as usize;
            data.extend_from_slice(&more);
            eof = v["eof"] == true;

            if short || eof {
                break;
            }
        }

        first["content_b64"] = json!(b64(&data));
        first["length"] = json!(data.len());
        first["eof"] = json!(eof || first["size"].as_u64().is_some_and(|s| offset + data.len() as u64 >= s));

        Ok(first)
    }
}
