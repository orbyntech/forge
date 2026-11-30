//! Plain-text container output: logfmt lines (`level=info msg="…"`) and
//! multi-line events (stack traces) joined into the line before them.

use serde_json::{Map, Value};

use crate::logs::{ContainerContext, LogEvent, LogStream, container_event};

/// Continuation lines join the event before them only within this time of it.
const JOIN_WINDOW_MS: i64 = 2_000;
/// Largest text (message plus `exception`) built from continuation lines;
/// later lines become events of their own.
pub const MAX_JOINED_BYTES: usize = 32 * 1024;

/// A logfmt line's fields. `None` unless the line has a `level=`, `lvl=` or
/// `severity=` field and at least one other field.
#[must_use]
pub fn logfmt(line: &str) -> Option<Map<String, Value>> {
    let mut out = Map::new();
    let mut rest = line.trim();

    while !rest.is_empty() {
        let eq = rest.find('=')?;
        let key = &rest[..eq];

        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) {
            return None;
        }

        rest = &rest[eq + 1..];

        let value = if let Some(q) = rest.strip_prefix('"') {
            let end = closing_quote(q)?;
            let v = q[..end].replace("\\\"", "\"").replace("\\\\", "\\");
            rest = &q[end + 1..];
            v
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let v = rest[..end].to_owned();
            rest = &rest[end..];
            v
        };

        out.insert(key.to_owned(), Value::String(value));
        rest = rest.trim_start();
    }

    let has_level = ["level", "lvl", "severity"].iter().any(|k| out.contains_key(*k));

    (has_level && out.len() > 1).then_some(out)
}

/// The index of the closing `"` in `s`, skipping `\"`.
fn closing_quote(s: &str) -> Option<usize> {
    let mut escaped = false;

    for (i, c) in s.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return Some(i),
            _ => escaped = false,
        }
    }

    None
}

/// Whether `line` continues the event before it: an indented line, a stack
/// frame (`at …`), an inner exception (`---> `, `Caused by:`), the start of
/// a Python traceback or a Go goroutine dump; inside such a block (`open`),
/// any line without a time or level prefix, such as Python's final
/// `ValueError: …` or Go's frame names.
#[must_use]
pub fn is_continuation(line: &str, open: bool) -> bool {
    if line.trim().is_empty() || line.trim_start().starts_with('{') {
        return false;
    }

    let indented = line.starts_with([' ', '\t']);

    indented || is_stack_line(line) || (open && !has_prefix(line))
}

/// Whether `line` belongs to an exception: a frame (`at …`), an inner
/// exception (`---> `, `Caused by:`), the start of a traceback or goroutine
/// dump, or an exception header such as `System.IO.IOException: disk`.
fn is_stack_line(line: &str) -> bool {
    let t = line.trim_start();
    let marker = ["at ", "---> ", "--- End of", "Caused by:", "Traceback (most recent call last)", "goroutine "]
        .iter()
        .any(|m| t.starts_with(m))
        || (t.starts_with("... ") && t.ends_with(" more"));

    marker || is_exception_header(line)
}

/// Whether `line` names an exception the way .NET and Java print one after
/// the message: a dotted type ending in `Exception` or `Error`, then `:` or
/// nothing (`System.NullReferenceException: Object reference …`,
/// `java.lang.IllegalStateException`). A bare `Error: …` is not one.
fn is_exception_header(line: &str) -> bool {
    if line.starts_with([' ', '\t']) {
        return false;
    }

    let head = line.split(':').next().unwrap_or_default();
    let typed = !head.is_empty()
        && head.contains('.')
        && head.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '`' | '+' | '$'));

    typed && (head.ends_with("Exception") || head.ends_with("Error"))
}

/// Whether a line starts a block whose following lines all continue it.
fn opens_block(line: &str) -> bool {
    let t = line.trim_start();

    t.starts_with("Traceback (most recent call last)") || t.starts_with("goroutine ")
}

/// Whether a line starts with a date, a time or a level word.
fn has_prefix(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default().trim_matches(['[', ']', '|', ':']);
    let b = first.as_bytes();
    let date = b.len() >= 8 && b[..2].iter().all(u8::is_ascii_digit) && matches!(b.get(2), Some(b':' | b'0'..=b'9'));

    date || crate::logs::LogLevel::parse_lenient(first).is_some()
}

/// Builds container events line by line, joining continuation lines of the
/// same container into the event before them, exception lines into its
/// `exception` and other indented lines into its message (within
/// [`JOIN_WINDOW_MS`] and up to [`MAX_JOINED_BYTES`]).
#[derive(Debug, Default)]
pub struct ContainerLines {
    events: Vec<LogEvent>,
    /// The last event started or continues a traceback or goroutine dump.
    open: bool,
}

impl ContainerLines {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one line: joined to the previous event, or a new event.
    pub fn push(&mut self, cx: &ContainerContext, stream: LogStream, ts_ms: i64, line: &str) {
        let line = line.trim_end_matches(['\n', '\r']);

        if let Some(last) = self.events.last_mut()
            && last.container_id.as_deref() == Some(cx.container_id.as_str())
            && last.node_ts.is_some_and(|t| (ts_ms - t.0).abs() <= JOIN_WINDOW_MS)
            && is_continuation(line, self.open)
            && join(last, line, self.open)
        {
            self.open = self.open || opens_block(line);

            return;
        }

        self.open = false;
        self.events.push(container_event(cx, stream, ts_ms, line));
    }

    /// The events, in the order their first lines came. An event left with
    /// no text at all (a blank line, or a prefix with nothing after it, that
    /// nothing joined) is dropped: it would only show as an empty row.
    #[must_use]
    pub fn into_events(self) -> Vec<LogEvent> {
        self.events.into_iter().filter(|e| !e.message.trim().is_empty() || e.exception.is_some()).collect()
    }
}

/// Joins a continuation line to `e`; `false` when that would pass the cap.
///
/// Exception lines (frames, inner exceptions, an exception header, anything
/// inside a traceback or after the exception started) go to `e.exception`.
/// Other indented lines, such as a banner or a multi-line message, extend the
/// message instead, so they are not shown as an exception.
fn join(e: &mut LogEvent, line: &str, open: bool) -> bool {
    let have = e.exception.as_ref().map_or(0, String::len) + e.message.len();

    if have + line.len() + 1 > MAX_JOINED_BYTES {
        return false;
    }

    if !(open || e.exception.is_some() || is_stack_line(line)) {
        if !e.message.is_empty() {
            e.message.push('\n');
        }

        e.message.push_str(line);

        return true;
    }

    match &mut e.exception {
        Some(x) => {
            x.push('\n');
            x.push_str(line);
        }
        None => e.exception = Some(line.to_owned()),
    }

    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: tests
mod tests {
    use super::*;
    use crate::{ServerId, Timestamp};

    fn cx(id: &str) -> ContainerContext {
        ContainerContext {
            service_id: None,
            server_id: ServerId::new(),
            container_id: id.into(),
            container_name: "api".into(),
            stack: None,
            now: Timestamp(9_000),
        }
    }

    #[test]
    fn logfmt_lines_give_their_fields() {
        let f = logfmt(r#"level=warn msg="disk \"data\" almost full" free=3%"#).unwrap();
        assert_eq!(f["level"], "warn");
        assert_eq!(f["msg"], r#"disk "data" almost full"#);
        assert_eq!(f["free"], "3%");
        assert!(logfmt("GET /x 200 a=b").is_none(), "not logfmt");
        assert!(logfmt("level=info").is_none(), "a level alone is not enough");
    }

    /// Found on the lab: each `at …` frame of a .NET exception was its own
    /// event with its own level.
    #[test]
    fn stack_traces_join_the_line_before_them() {
        let (a, b) = (cx("c1"), cx("c2"));
        let mut l = ContainerLines::new();
        l.push(&a, LogStream::Stdout, 1_000, "[16:59:23 ERR] Request failed");
        l.push(&a, LogStream::Stdout, 1_001, "System.InvalidOperationException: boom");
        l.push(&a, LogStream::Stdout, 1_001, "   at Api.Orders.Get() in /src/Orders.cs:line 12");
        l.push(&a, LogStream::Stdout, 1_002, " ---> System.IO.IOException: disk");
        l.push(&b, LogStream::Stdout, 1_002, "   at Other.Container()");
        l.push(&a, LogStream::Stdout, 9_000, "   at Late.Frame()");
        let e = l.into_events();

        assert_eq!(e.len(), 3, "{e:#?}");
        assert_eq!(e[0].message, "Request failed");
        let x = e[0].exception.as_deref().unwrap();
        assert!(x.starts_with("System.InvalidOperationException: boom"), "the header joins the message before it: {x}");
        assert!(x.contains("at Api.Orders.Get()"));
        assert!(x.contains("---> System.IO.IOException"));
        assert_eq!(e[1].container_id.as_deref(), Some("c2"), "another container's line is not joined");
        assert!(e[2].exception.is_none(), "too late to join");
    }

    /// Found on the lab: Serilog's console sink prints the exception header
    /// on its own line after the message, and with stack traces turned off
    /// there are no frames, so the header was an Information event alone.
    #[test]
    fn an_exception_header_alone_joins_the_error_before_it() {
        let a = cx("c1");
        let mut l = ContainerLines::new();
        l.push(
            &a,
            LogStream::Stdout,
            1_000,
            "[01:16:33 Genie.Api [Error] Unhandled exception on \"POST\" \"/api/v1/x\"",
        );
        l.push(
            &a,
            LogStream::Stdout,
            1_000,
            "System.NullReferenceException: Object reference not set to an instance of an object.",
        );
        l.push(&a, LogStream::Stdout, 1_100, "Error: not an exception type, a plain line");
        let e = l.into_events();

        assert_eq!(e.len(), 2, "{e:#?}");
        assert_eq!(
            e[0].exception.as_deref(),
            Some("System.NullReferenceException: Object reference not set to an instance of an object.")
        );
        assert!(e[1].exception.is_none());
    }

    /// Found on the lab: an ASCII-art banner (indented lines after an empty
    /// message) showed as an empty event with an `exception`.
    #[test]
    fn indented_lines_that_are_not_a_stack_extend_the_message() {
        let a = cx("c1");
        let mut l = ContainerLines::new();
        l.push(&a, LogStream::Stdout, 1_000, "");
        l.push(&a, LogStream::Stdout, 1_000, " ██╗    ██╗ ██████╗");
        l.push(&a, LogStream::Stdout, 1_000, " ██║    ██║██╔═══██╗");
        l.push(&a, LogStream::Stdout, 1_200, "");
        l.push(&a, LogStream::Stdout, 1_200, "Listening on :8080");
        l.push(&a, LogStream::Stdout, 1_200, "    with 4 workers");
        l.push(&a, LogStream::Stdout, 1_300, "[06:19:49 Genie.Api [Information] ");
        let e = l.into_events();

        assert_eq!(e.len(), 2, "{e:#?}");
        assert!(e[0].exception.is_none(), "{e:#?}");
        assert_eq!(e[0].message, " ██╗    ██╗ ██████╗\n ██║    ██║██╔═══██╗");
        assert!(e[1].exception.is_none());
        assert_eq!(e[1].message, "Listening on :8080\n    with 4 workers");
    }

    #[test]
    fn python_tracebacks_and_go_panics_join() {
        let a = cx("c1");
        let mut l = ContainerLines::new();
        l.push(&a, LogStream::Stderr, 1_000, "ERROR:root:job failed");
        l.push(&a, LogStream::Stderr, 1_000, "Traceback (most recent call last):");
        l.push(&a, LogStream::Stderr, 1_000, "  File \"app.py\", line 3, in <module>");
        l.push(&a, LogStream::Stderr, 1_000, "ValueError: bad input");
        l.push(&a, LogStream::Stderr, 1_100, "2026-11-29T10:00:00Z INFO next job");
        l.push(&a, LogStream::Stderr, 2_000, "panic: nil map");
        l.push(&a, LogStream::Stderr, 2_000, "goroutine 1 [running]:");
        l.push(&a, LogStream::Stderr, 2_000, "main.main()");
        l.push(&a, LogStream::Stderr, 2_000, "\t/app/main.go:5 +0x1d");
        let e = l.into_events();

        assert_eq!(e.len(), 3, "{e:#?}");
        assert!(e[0].exception.as_deref().unwrap().ends_with("ValueError: bad input"));
        assert_eq!(e[1].message, "next job");
        assert!(e[2].exception.as_deref().unwrap().contains("main.main()"));
    }

    #[test]
    fn joined_text_is_capped() {
        let a = cx("c1");
        let mut l = ContainerLines::new();
        l.push(&a, LogStream::Stdout, 1_000, "failed");
        let frame = format!("   at {}", "x".repeat(1_000));

        for _ in 0..40 {
            l.push(&a, LogStream::Stdout, 1_000, &frame);
        }

        let e = l.into_events();
        assert!(e[0].exception.as_ref().unwrap().len() <= MAX_JOINED_BYTES);
        assert!(e.len() > 1, "lines past the cap are events of their own");
    }
}
