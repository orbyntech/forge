//! Docker timestamps and the demultiplexing of a container's output.

use super::Stream;

/// Longest partial line held while waiting for its newline.
pub(super) const MAX_PARTIAL: usize = forge_proto::messages::MAX_CONTAINER_LINE_BYTES;

/// Epoch nanoseconds of Docker's RFC 3339 timestamp
/// (`2024-05-01T10:00:00.123456789Z`).
#[must_use]
pub fn parse_ts_ns(s: &str) -> Option<i64> {
    let (secs, frac) = match s.split_once('.') {
        Some((a, b)) => (a.to_owned() + "Z", b.trim_end_matches('Z')),
        None => (s.to_owned(), ""),
    };

    if !frac.bytes().all(|b| b.is_ascii_digit()) || frac.len() > 9 {
        return None;
    }

    let ms = forge_core::logs::parse_rfc3339_ms(&secs)?;
    let nanos: i64 = if frac.is_empty() { 0 } else { format!("{frac:0<9}").parse().ok()? };

    ms.checked_mul(1_000_000)?.checked_add(nanos)
}

/// A line of `logs?timestamps=1`: Docker's timestamp, a space, the text.
#[must_use]
pub fn split_timestamp(raw: &[u8]) -> Option<(i64, String)> {
    let space = raw.iter().position(|b| *b == b' ')?;
    let ts = parse_ts_ns(std::str::from_utf8(&raw[..space]).ok()?)?;
    let mut text = &raw[space + 1..];
    if text.last() == Some(&b'\r') {
        text = &text[..text.len() - 1];
    }

    Some((ts, String::from_utf8_lossy(text).into_owned()))
}

/// Splits Docker's log stream into whole lines as chunks arrive: the
/// 8-byte frame headers of a non-TTY container (stream, 0, 0, 0, length),
/// or the raw bytes of a TTY container (all stdout).
#[derive(Debug, Default)]
pub struct Demux {
    tty: bool,
    /// Bytes of an incomplete frame header or body.
    pending: Vec<u8>,
    /// The incomplete last line of stdout and of stderr.
    partial: [Vec<u8>; 2],
}

impl Demux {
    #[must_use]
    pub fn new(tty: bool) -> Self {
        Self { tty, ..Self::default() }
    }

    /// Feeds a chunk; returns the lines it completed (without newline).
    pub fn push(&mut self, chunk: &[u8]) -> Vec<(Stream, Vec<u8>)> {
        let mut out = Vec::new();

        if self.tty {
            self.text(Stream::Stdout, chunk, &mut out);
            return out;
        }

        self.pending.extend_from_slice(chunk);
        let mut i = 0;

        while self.pending.len() - i >= 8 {
            let h = &self.pending[i..i + 8];
            let len = u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize;
            if self.pending.len() - i - 8 < len {
                break;
            }

            let stream = if h[0] == 2 { Stream::Stderr } else { Stream::Stdout };
            let body = self.pending[i + 8..i + 8 + len].to_vec();
            self.text(stream, &body, &mut out);
            i += 8 + len;
        }

        self.pending.drain(..i);

        out
    }

    fn text(&mut self, stream: Stream, mut data: &[u8], out: &mut Vec<(Stream, Vec<u8>)>) {
        let part = &mut self.partial[usize::from(stream == Stream::Stderr)];

        while let Some(nl) = data.iter().position(|b| *b == b'\n') {
            part.extend_from_slice(&data[..nl]);
            out.push((stream, std::mem::take(part)));
            data = &data[nl + 1..];
        }

        part.extend_from_slice(data);

        // A line that never ends is cut, so memory stays bounded.
        if part.len() > MAX_PARTIAL {
            out.push((stream, std::mem::take(part)));
        }
    }
}
