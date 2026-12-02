//! Output capture for the command history: everything the CLI prints goes to
//! the terminal unchanged and, while a recording is active, into a
//! size-capped buffer as well (a tee, so streaming output still streams).
//!
//! The CLI's own printing goes through [`outln!`], [`outp!`], [`errln!`] and
//! [`errp!`] (drop-in replacements for `println!` and friends) and through
//! `out.rs`, which calls [`tee`]. Raw byte streams of interactive sessions
//! (terminal, exec, Docker attach) are not captured.

use std::sync::{Mutex, PoisonError};

/// Most output kept per entry; the rest is counted and replaced by a marker.
pub const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Default)]
struct Buffer {
    bytes: Vec<u8>,
    dropped: u64,
    /// The command printed a secret: nothing of its output is kept.
    sensitive: bool,
}

/// What a recording keeps instead of the output of a command that prints a
/// secret (a password, token or signing secret).
pub const SENSITIVE_NOTE: &str = "[output not recorded: this command prints a secret]\n";

// The process prints from anywhere (macros, panics, helpers), so the capture
// is process-wide like `out.rs`'s settings; the CLI runs one command per process.
static CAPTURE: Mutex<Option<Buffer>> = Mutex::new(None);

/// Starts capturing (clears anything captured before).
pub fn start() {
    *CAPTURE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Buffer::default());
}

/// Marks this invocation as printing a secret: what was captured so far is
/// dropped and nothing more is kept, so the history records only the command
/// line, exit code and a note. Call it before printing the secret.
pub fn sensitive() {
    let mut guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some(buf) = guard.as_mut() {
        buf.sensitive = true;
        buf.bytes.clear();
        buf.dropped = 0;
    }
}

/// Stops capturing and returns the text and the number of bytes cut off.
pub fn take() -> Option<(String, u64)> {
    let buf = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner).take()?;

    if buf.sensitive {
        return Some((SENSITIVE_NOTE.to_owned(), 0));
    }

    Some((String::from_utf8_lossy(&buf.bytes).into_owned(), buf.dropped))
}

/// Adds `bytes` to the capture when one is active.
pub fn tee(bytes: &[u8]) {
    let mut guard = CAPTURE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(buf) = guard.as_mut() else { return };

    if buf.sensitive {
        return;
    }

    let room = MAX_BYTES.saturating_sub(buf.bytes.len());
    let kept = bytes.len().min(room);
    buf.bytes.extend_from_slice(&bytes[..kept]);
    buf.dropped += (bytes.len() - kept) as u64;
}

/// `println!` that is also captured.
pub fn stdout_line(s: &str) {
    println!("{s}");
    tee(s.as_bytes());
    tee(b"\n");
}

/// `print!` that is also captured.
pub fn stdout_text(s: &str) {
    print!("{s}");
    tee(s.as_bytes());
}

/// `eprintln!` that is also captured.
pub fn stderr_line(s: &str) {
    eprintln!("{s}");
    tee(s.as_bytes());
    tee(b"\n");
}

/// `eprint!` that is also captured.
pub fn stderr_text(s: &str) {
    eprint!("{s}");
    tee(s.as_bytes());
}

/// Removes ANSI escape sequences (colours, cursor moves) from captured text.
#[must_use]
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }

        // CSI: ESC [ params final-byte; OSC: ESC ] … BEL or ESC \; others: one char.
        match chars.next() {
            Some('[') => {
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(n) = chars.next() {
                    if n == '\x07' || (n == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    out
}

/// `println!` that is also recorded in the command history.
#[macro_export]
macro_rules! outln {
    () => { $crate::history::capture::stdout_line("") };
    ($($a:tt)*) => { $crate::history::capture::stdout_line(&format!($($a)*)) };
}

/// `print!` that is also recorded in the command history.
#[macro_export]
macro_rules! outp {
    ($($a:tt)*) => { $crate::history::capture::stdout_text(&format!($($a)*)) };
}

/// `eprintln!` that is also recorded in the command history.
#[macro_export]
macro_rules! errln {
    () => { $crate::history::capture::stderr_line("") };
    ($($a:tt)*) => { $crate::history::capture::stderr_line(&format!($($a)*)) };
}

/// `eprint!` that is also recorded in the command history.
#[macro_export]
macro_rules! errp {
    ($($a:tt)*) => { $crate::history::capture::stderr_text(&format!($($a)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colours_and_osc() {
        assert_eq!(strip_ansi("\x1b[1;31mred\x1b[0m plain \x1b]8;;http://x\x07link"), "red plain link");
    }

    #[test]
    fn sensitive_output_is_never_kept() {
        start();
        tee(b"resolving item\n");
        sensitive();
        tee(b"hunter2\n");
        let (text, dropped) = take().expect("capture");
        assert_eq!(text, SENSITIVE_NOTE);
        assert_eq!(dropped, 0);
        assert!(!text.contains("hunter2") && !text.contains("resolving"));
    }
}
