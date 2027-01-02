//! The typed confirmation of a delete: the person retypes the name
//! of what goes, read from the controlling terminal, never from standard
//! input. A pipe, a here-document or `--yes` cannot answer it, so a script
//! cannot delete through the CLI; it asks a person or uses the console.
//!
//! A program can start the command with a terminal that nobody sees (a
//! hidden console window on Windows). So the question also goes to standard
//! error when that is not a terminal, and the command stops waiting after
//! [`UNATTENDED_WAIT`] when standard input is not one.

use std::fs::File;
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::time::Duration;

use crate::Global;
use crate::error::{CliError, Exit, Result};

/// Longest wait for the answer when standard input is not a terminal.
const UNATTENDED_WAIT: Duration = Duration::from_secs(60);

/// What a delete asks before it runs.
pub(crate) struct DeletePrompt<'a> {
    /// The question, such as `Delete project shop on https://forge.example?`.
    pub what: &'a str,
    /// The text the person must type: the resource's name, its id when it
    /// has no name, or a fixed word for bulk operations.
    pub expected: &'a str,
    /// Whether `--yes` was passed: it no longer skips the question, so a
    /// one-line notice says so.
    pub yes: bool,
}

/// Asks a person at the terminal to retype `expected` before a delete.
pub(crate) fn confirm_delete(g: &Global, p: &DeletePrompt<'_>) -> Result<()> {
    if p.yes {
        crate::errln!("note: --yes no longer skips the confirmation of a delete; type the name when asked");
    }

    if g.non_interactive {
        return Err(no_terminal(p.what));
    }

    let Ok((input, mut output)) = open_terminal() else {
        return Err(no_terminal(p.what));
    };

    let stdin = std::io::stdin();
    let wait = (!stdin.is_terminal()).then_some(UNATTENDED_WAIT);

    if !std::io::stderr().is_terminal() {
        crate::errln!("{}\nType `{}` at the terminal to confirm.", p.what, p.expected);
    }

    write!(output, "{}\nType `{}` to confirm: ", p.what, p.expected)?;
    output.flush()?;

    let Some(line) = read_answer(input, wait)? else {
        // The next prompt of the shell starts on its own line.
        writeln!(output)?;
        return Err(unanswered(p.what));
    };

    if typed_matches(&line, p.expected) {
        Ok(())
    } else {
        Err(CliError::new(
            Exit::General,
            format!("cancelled: the text did not match `{}`; nothing was deleted", p.expected),
        )
        .with_code("cancelled"))
    }
}

/// One line from `input`, or `None` when none came within `wait` (`None`:
/// waits as long as it takes). The reading thread then ends with the process.
fn read_answer(mut input: impl BufRead + Send + 'static, wait: Option<Duration>) -> std::io::Result<Option<String>> {
    let mut read = move || {
        let mut line = String::new();
        input.read_line(&mut line).map(|_| line)
    };

    let Some(wait) = wait else { return read().map(Some) };
    let (tx, rx) = std::sync::mpsc::channel();

    // Nobody listens any more after the wait: the answer is dropped.
    std::thread::spawn(move || drop(tx.send(read())));

    rx.recv_timeout(wait).ok().transpose()
}

/// Whether the line the person typed names `expected`: the same text, with
/// surrounding white space and the line ending ignored. An empty expectation
/// never matches, so a bug that loses the name cannot confirm a delete.
pub(crate) fn typed_matches(line: &str, expected: &str) -> bool {
    let expected = expected.trim();

    !expected.is_empty() && line.trim() == expected
}

fn no_terminal(what: &str) -> CliError {
    CliError::usage(format!(
        "{what}: deletes need a person at a terminal to type the name (piped input and --yes cannot confirm one); run it in a terminal or use the console"
    ))
    .with_code("confirmation_needs_terminal")
}

fn unanswered(what: &str) -> CliError {
    CliError::usage(format!(
        "{what}: nobody typed the name within {} seconds; nothing was deleted. Run it in a terminal or use the console",
        UNATTENDED_WAIT.as_secs()
    ))
    .with_code("confirmation_needs_terminal")
}

/// The controlling terminal: a reader and a writer.
#[cfg(unix)]
pub(crate) fn open_terminal() -> std::io::Result<(BufReader<File>, File)> {
    let tty = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    let out = tty.try_clone()?;

    Ok((BufReader::new(tty), out))
}

/// The console of this process: `CONIN$` to read, `CONOUT$` to write.
#[cfg(windows)]
pub(crate) fn open_terminal() -> std::io::Result<(BufReader<File>, File)> {
    let input = std::fs::OpenOptions::new().read(true).write(true).open("CONIN$")?;
    let out = std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$")?;

    Ok((BufReader::new(input), out))
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn open_terminal() -> std::io::Result<(BufReader<File>, File)> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no terminal"))
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};
    use std::time::Duration;

    use super::{read_answer, typed_matches};

    #[test]
    fn an_answer_is_read_and_silence_ends_the_wait() {
        let typed = || Cursor::new(b"shop\n".to_vec());
        assert_eq!(read_answer(typed(), None).unwrap().as_deref(), Some("shop\n"));
        assert_eq!(read_answer(typed(), Some(Duration::from_secs(30))).unwrap().as_deref(), Some("shop\n"));

        // A pipe that stays open and never gets a line.
        let (silent, _open) = std::io::pipe().unwrap();
        assert_eq!(read_answer(BufReader::new(silent), Some(Duration::from_millis(20))).unwrap(), None);
    }

    #[test]
    fn only_the_exact_name_confirms() {
        assert!(typed_matches("shop\n", "shop"));
        assert!(typed_matches("  shop \r\n", "shop"));
        assert!(!typed_matches("yes\n", "shop"));
        assert!(!typed_matches("Shop\n", "shop"));
        assert!(!typed_matches("sho\n", "shop"));
        assert!(!typed_matches("shop2\n", "shop"));
        assert!(!typed_matches("\n", "shop"));
    }

    #[test]
    fn an_empty_name_never_confirms() {
        assert!(!typed_matches("\n", ""));
        assert!(!typed_matches("  \n", "  "));
    }
}
