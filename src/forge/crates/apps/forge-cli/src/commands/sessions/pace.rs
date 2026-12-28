//! When each part of a recording is shown (D-341). The console's player keeps
//! the same pace (`components/recordings/pace.ts`): change both.

/// One line of output, in seconds: about 3 lines a second.
const LINE: f64 = 0.3;
/// Output that came in one go takes no longer than this, however long it is.
const OUTPUT: f64 = 20.0;
/// Longest wait when nothing happened.
const PAUSE: f64 = 1.0;
/// Parts closer than this came in one go.
const TOGETHER: f64 = 0.1;

/// No session is longer, whatever a file says: a year.
const LONGEST: f64 = 31_536_000.0;

/// Something the screen showed: at most one line, and when, in seconds from
/// the start.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Part {
    pub at: f64,
    pub text: String,
}

/// What an asciicast v2 file shows, a line at a time and as it happened.
pub(super) fn parts(cast: &str) -> Vec<Part> {
    let mut last = 0.0_f64;

    // The first line is the header.
    cast.lines()
        .skip(1)
        .filter_map(|l| serde_json::from_str::<(f64, String, String)>(l).ok())
        .filter(|(_, kind, _)| kind == "o")
        .flat_map(|(at, _, text)| {
            // Time does not run back.
            last = last.max(at).min(LONGEST);
            let at = last;
            text.split_inclusive('\n').map(|t| Part { at, text: t.to_owned() }).collect::<Vec<_>>()
        })
        .collect()
}

/// The same pace for every session: lines come one after the other, and
/// nobody waits long.
pub(super) fn even(mut parts: Vec<Part>) -> Vec<Part> {
    let (mut at, mut before, mut whole) = (0.0, 0.0, false);

    // The next text starts a line, which takes its time.
    let mut fresh = true;

    for run in parts.chunk_by_mut(|a, b| b.at - a.at < TOGETHER) {
        let mut draws = whole;

        for p in run.iter() {
            whole = whole_after(&p.text, whole);
            draws |= whole || places(&p.text);
        }

        let lines = run.iter().filter(|p| p.text.ends_with('\n')).count().max(1);

        // More lines than that do not fit into a recording.
        let lines = f64::from(u32::try_from(lines).unwrap_or(u32::MAX));
        let line = if draws { 0.0 } else { LINE.min(OUTPUT / lines) };

        for p in run {
            let wait = (p.at - before).min(PAUSE);
            before = p.at;
            at += if fresh { wait.max(line) } else { wait };
            p.at = at;
            fresh = p.text.ends_with('\n');
        }
    }

    parts
}

/// Whether a program has the whole screen after `text`, as `vi` does, when
/// `before` says so before it.
fn whole_after(text: &str, before: bool) -> bool {
    let last = |end: &str| ["1049", "1047", "47"].iter().filter_map(|m| text.rfind(&format!("\x1b[?{m}{end}"))).max();

    match (last("h"), last("l")) {
        (None, None) => before,
        (on, off) => on > off,
    }
}

/// Whether the program puts text at places of its own, as `top` does: line
/// by line says nothing there. `clear` is no such program.
fn places(text: &str) -> bool {
    text.split("\x1b[").skip(1).zip(text.split("\x1b[").skip(2).map(Some).chain([None])).any(|(code, next)| {
        let Some(rest) = code.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';').strip_prefix('H') else {
            return false;
        };

        !(rest.is_empty() && next.is_some_and(|n| n.starts_with("2J") || n.starts_with("3J") || n.starts_with('J')))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When each part is shown at the even pace, in ms.
    fn times(output: &[(f64, &str)]) -> Vec<f64> {
        let lines: Vec<String> =
            output.iter().map(|(at, text)| serde_json::json!([at, "o", text]).to_string()).collect();
        let cast = format!("{{\"version\":2}}\n{}\n", lines.join("\n"));

        even(parts(&cast)).iter().map(|p| (p.at * 1000.0).round()).collect()
    }

    // The same cases as in the console's recordings.test.ts.

    #[test]
    fn a_line_at_a_time_however_fast_they_came() {
        assert_eq!(times(&[(0.0, "a\r\nb\r\nc\r\n")]), [300.0, 600.0, 900.0]);
        assert_eq!(times(&[(0.0, "a\r\n"), (0.001, "b\r\n"), (5.0, "c\r\n")]), [300.0, 600.0, 1600.0]);
    }

    #[test]
    fn typing_as_it_was_typed() {
        assert_eq!(
            times(&[(0.0, "$ "), (0.5, "l"), (0.7, "s"), (0.9, "\r\n"), (0.91, "file\r\n")]),
            [300.0, 800.0, 1000.0, 1200.0, 1500.0]
        );
    }

    #[test]
    fn one_long_output_takes_twenty_seconds_at_most() {
        assert_eq!(times(&[(0.0, &"x\r\n".repeat(30_000))]).last(), Some(&20_000.0));
    }

    #[test]
    fn the_screen_of_a_program_comes_in_one_go() {
        assert_eq!(times(&[(0.0, "\x1b[H1\r\n2\r\n3"), (3.0, "\x1b[H4\r\n5")]), [0.0, 0.0, 0.0, 1000.0, 1000.0]);
        assert_eq!(times(&[(0.0, "\x1b[H\x1b[2J\x1b[3J$ "), (0.01, "a\r\nb\r\n")]), [300.0, 310.0, 610.0]);
        assert_eq!(
            times(&[(0.0, "\x1b[?1049h"), (0.2, "~\r\n~\r\n"), (0.4, "\x1b[?1049l"), (0.6, "a\r\nb\r\n")]),
            [0.0, 200.0, 200.0, 400.0, 600.0, 900.0]
        );
    }

    #[test]
    fn sizes_and_broken_lines_are_left_out() {
        let cast = "{\"version\":2}\n[1.0,\"r\",\"80x24\"]\n[2.0,\"o\",\"a\"]\nnonsense\n[1.5,\"o\",\"b\"]\n[3";
        assert_eq!(parts(cast), [Part { at: 2.0, text: "a".into() }, Part { at: 2.0, text: "b".into() }]);
    }
}
