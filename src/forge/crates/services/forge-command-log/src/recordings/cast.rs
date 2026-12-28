//! asciicast v2: a header line, then one line for each event.
//! <https://docs.asciinema.org/manual/asciicast/v2/>

use std::time::Duration;

use forge_core::remote::TermSize;
use serde::Serialize;

#[derive(Debug, Serialize)]
struct Header {
    version: u8,
    width: u32,
    height: u32,
    /// Seconds since 1970.
    timestamp: i64,
}

/// A line of the file, with its line break.
fn line<T: Serialize>(value: &T) -> String {
    // Numbers and text cannot fail to serialise.
    serde_json::to_string(value).map_or_else(
        |_| String::new(),
        |mut l| {
            l.push('\n');
            l
        },
    )
}

pub(super) fn header(size: TermSize, started_ms: i64) -> String {
    line(&Header { version: 2, width: size.cols, height: size.rows, timestamp: started_ms / 1_000 })
}

fn event(at_ms: i64, kind: &str, data: &str) -> String {
    let at = Duration::from_millis(u64::try_from(at_ms).unwrap_or(0));

    line(&(at.as_secs_f64(), kind, data))
}

pub(super) fn resize(at_ms: i64, size: TermSize) -> String {
    event(at_ms, "r", &format!("{}x{}", size.cols, size.rows))
}

/// Turns output into events. A character can be split between two reads:
/// its first bytes wait for the rest.
#[derive(Debug, Default)]
pub(super) struct Text {
    rest: Vec<u8>,
}

impl Text {
    /// The event for `data`; empty while only a part of a character came.
    pub(super) fn output(&mut self, at_ms: i64, data: &[u8]) -> String {
        self.rest.extend_from_slice(data);

        let whole = match std::str::from_utf8(&self.rest) {
            Ok(_) => self.rest.len(),
            // `None`: the bytes at the end may still become a character.
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            // Not text; what follows the broken byte may be split as well.
            Err(_) => self.rest.len() - split_tail(&self.rest),
        };

        let text = String::from_utf8_lossy(&self.rest[..whole]).into_owned();
        self.rest.drain(..whole);

        if text.is_empty() { text } else { event(at_ms, "o", &text) }
    }
}

/// How many bytes at the end begin a character that is not complete.
fn split_tail(bytes: &[u8]) -> usize {
    (1..=bytes.len().min(3))
        .find(|n| {
            let tail = &bytes[bytes.len() - n..];

            tail[0] >= 0xc2 && std::str::from_utf8(tail).is_err_and(|e| e.error_len().is_none())
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_like_asciicast() {
        assert_eq!(
            header(TermSize { cols: 80, rows: 24 }, 1_700_000_000_123),
            "{\"version\":2,\"width\":80,\"height\":24,\"timestamp\":1700000000}\n"
        );
        assert_eq!(resize(1_500, TermSize { cols: 100, rows: 30 }), "[1.5,\"r\",\"100x30\"]\n");
    }

    #[test]
    fn a_split_character_waits_for_its_rest() {
        let mut t = Text::default();
        assert_eq!(t.output(0, b"a\xe2\x82"), "[0.0,\"o\",\"a\"]\n");
        assert_eq!(t.output(250, b"\xac\r\n"), "[0.25,\"o\",\"\u{20ac}\\r\\n\"]\n");
        assert_eq!(t.output(0, b"\xff ok \xe2\x82"), "[0.0,\"o\",\"\u{fffd} ok \"]\n");
        assert_eq!(t.output(0, b"\xac"), "[0.0,\"o\",\"\u{20ac}\"]\n");
    }
}
