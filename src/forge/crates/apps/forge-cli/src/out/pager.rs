//! Paging long human output: `$PAGER`, `less` or a built-in pager.

use std::io::Write as _;

use super::{DIM, RESET};

/// Shows `text` in `$PAGER`, `less` (Unix) or the built-in pager. `false`
/// when no pager could run (the caller prints plainly).
pub(super) fn page(text: &str, rows: usize) -> bool {
    let pager = std::env::var("FORGE_PAGER").or_else(|_| std::env::var("PAGER")).ok().filter(|p| !p.trim().is_empty());
    let cmd = match pager.as_deref() {
        Some("cat") => return false,
        Some(p) => Some(p.to_owned()),
        None if cfg!(windows) => None,
        None => Some("less".to_owned()),
    };

    if let Some(cmd) = cmd {
        let mut parts = cmd.split_whitespace();
        let Some(prog) = parts.next() else { return false };
        let mut c = std::process::Command::new(prog);
        c.args(parts).stdin(std::process::Stdio::piped());

        if std::env::var_os("LESS").is_none() {
            // Quit when it fits, keep colours, leave the text on screen.
            c.env("LESS", "FRX");
        }

        if let Ok(mut child) = c.spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                // A user quitting early closes the pipe: not an error.
                let _ = stdin.write_all(text.as_bytes());
            }

            let _ = child.wait();

            return true;
        }
    }

    builtin_pager(text, rows)
}

/// A minimal pager: a screen at a time; Space/PgDn next page, Enter/Down
/// one line, `q`/Esc quits.
pub(super) fn builtin_pager(text: &str, rows: usize) -> bool {
    use crossterm::event::{Event, KeyCode, KeyEventKind, read};
    use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
    let lines: Vec<&str> = text.lines().collect();
    let mut stdout = std::io::stdout().lock();
    let mut shown = 0usize;
    let mut step = rows.saturating_sub(1).max(1);

    while shown < lines.len() {
        let end = (shown + step).min(lines.len());

        for l in &lines[shown..end] {
            let _ = writeln!(stdout, "{l}");
        }

        shown = end;

        if shown >= lines.len() {
            break;
        }

        let pct = shown * 100 / lines.len();
        let _ = write!(stdout, "{DIM}-- more ({pct}%) · space: page · enter: line · q: quit --{RESET}");
        let _ = stdout.flush();

        if enable_raw_mode().is_err() {
            let _ = writeln!(stdout);

            for l in &lines[shown..] {
                let _ = writeln!(stdout, "{l}");
            }

            return true;
        }

        let action = loop {
            match read() {
                Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Char('q' | 'Q') | KeyCode::Esc => break None,
                    KeyCode::Char('c') if k.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => break None,
                    KeyCode::Enter | KeyCode::Down | KeyCode::Char('j') => break Some(1),
                    KeyCode::Char(' ') | KeyCode::PageDown | KeyCode::Char('f') => break Some(rows - 1),
                    _ => {}
                },
                Ok(_) => {}
                Err(_) => break None,
            }
        };

        let _ = disable_raw_mode();
        let _ = write!(stdout, "\r\x1b[2K");

        match action {
            Some(n) => step = n.max(1),
            None => {
                let _ = stdout.flush();
                return true;
            }
        }
    }

    let _ = stdout.flush();

    true
}
