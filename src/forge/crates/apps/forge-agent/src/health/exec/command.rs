//! The command a check runs, and what its result reports.

use forge_catalog::health::{Interpreter, Probe};

use super::*;

/// The command of a native run: program and arguments, and what it reads
/// on stdin (a shell probe's script; the interpreter is named explicitly
/// and no shell of ours ever sees the text).
#[must_use]
pub fn native_command(probe: &Probe) -> Option<(Vec<String>, Option<String>)> {
    match probe {
        Probe::Exec(e) => Some((e.argv.clone(), None)),
        Probe::Shell(s) => Some((vec![interpreter(s.interpreter).to_owned()], Some(s.script.clone()))),
        Probe::Http(_) | Probe::Tcp(_) => None,
    }
}

/// The command of a run inside a container: the exec'd argv. A shell
/// probe's script is one argument of its interpreter (`sh -c <script>`):
/// the Engine API's exec gives a command no stdin without a hijacked
/// connection. The script is therefore in the process list, of the
/// container and of the host.
#[must_use]
pub fn container_command(probe: &Probe) -> Option<Vec<String>> {
    match probe {
        Probe::Exec(e) => Some(e.argv.clone()),
        Probe::Shell(s) => Some(vec![interpreter(s.interpreter).to_owned(), "-c".to_owned(), s.script.clone()]),
        Probe::Http(_) | Probe::Tcp(_) => None,
    }
}

pub(crate) const fn interpreter(i: Interpreter) -> &'static str {
    match i {
        Interpreter::Sh => "sh",
        Interpreter::Bash => "bash",
    }
}

/// The exit codes that pass, and whether a failed run's output is reported.
pub(crate) fn expectations(probe: &Probe) -> (&[i32], bool) {
    match probe {
        Probe::Exec(e) => (&e.expected_exit_codes, e.show_output),
        Probe::Shell(s) => (&s.expected_exit_codes, s.show_output),
        Probe::Http(_) | Probe::Tcp(_) => (&[], false),
    }
}

/// A run's output as it may leave the helper: its end, printable ASCII
/// only, runs of anything else as one space, at most [`MAX_DETAIL`] bytes.
#[must_use]
pub fn sanitize(output: &[u8]) -> String {
    let mut out = String::new();
    let mut gap = false;

    for b in output {
        if b.is_ascii_graphic() {
            if gap && !out.is_empty() {
                out.push(' ');
            }

            gap = false;
            out.push(char::from(*b));
        } else {
            gap = true;
        }
    }

    let cut = out.len().saturating_sub(MAX_DETAIL);

    out.split_off(cut)
}

/// The result of a run that ended with `code`. The output leaves the
/// helper only for a failed run of a check that asks for it.
#[must_use]
pub fn exited(probe: &Probe, code: i32, output: &[u8]) -> ExecResult {
    let (expected, show_output) = expectations(probe);
    let passed = expected.contains(&code);

    ExecResult::Exited { code, passed, output: if passed || !show_output { String::new() } else { sanitize(output) } }
}
