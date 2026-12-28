//! The typed confirmation of a delete: the person retypes the name
//! of what goes, read from the controlling terminal, never from standard
//! input. A pipe, a here-document or `--yes` cannot answer it, so a script
//! cannot delete through the CLI; it asks a person or uses the console.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};

use crate::Global;
use crate::error::{CliError, Exit, Result};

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

    let Ok((mut input, mut output)) = open_terminal() else {
        return Err(no_terminal(p.what));
    };

    write!(output, "{}\nType `{}` to confirm: ", p.what, p.expected)?;
    output.flush()?;
    let mut line = String::new();
    input.read_line(&mut line)?;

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
    use super::typed_matches;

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
