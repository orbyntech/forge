//! The local terminal: raw mode, its size and the keyboard input task.

#[cfg(not(windows))]
use tokio::io::AsyncReadExt;

use crate::error::{CliError, Exit, Result};

/// Restores the terminal when dropped (also on errors and panics).
pub(super) struct RawMode;

impl RawMode {
    pub(super) fn enable() -> Result<Self> {
        crossterm::terminal::enable_raw_mode().map_err(|e| CliError::new(Exit::General, format!("raw mode: {e}")))?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

pub(super) fn term_size() -> (u16, u16) {
    crossterm::terminal::size().unwrap_or((120, 32))
}

/// Keyboard input as bytes for the remote terminal, and size changes.
pub(super) enum Input {
    Bytes(Vec<u8>),
    Resize(u16, u16),
    Closed,
}

/// Reads the local terminal. Unix: raw bytes from stdin (exact, including
/// pastes), size polled. Windows: console key events translated to xterm
/// sequences, since the console does not deliver escape sequences; keys that
/// came together are sent together.
pub(super) fn spawn_input() -> tokio::sync::mpsc::Receiver<Input> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    #[cfg(not(windows))]
    {
        let tx2 = tx.clone();
        tokio::spawn(async move {
            let mut stdin = tokio::io::stdin();
            let mut buf = vec![0u8; 8192];

            loop {
                match stdin.read(&mut buf).await {
                    Ok(0) | Err(_) => {
                        let _ = tx2.send(Input::Closed).await;
                        break;
                    }
                    Ok(n) => {
                        if tx2.send(Input::Bytes(buf[..n].to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });
        tokio::spawn(async move {
            let mut last = term_size();
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(400));

            loop {
                tick.tick().await;
                let now = term_size();
                if now != last {
                    last = now;

                    if tx.send(Input::Resize(now.0, now.1)).await.is_err() {
                        break;
                    }
                }
            }
        });
    }
    #[cfg(windows)]
    {
        std::thread::spawn(move || {
            use crossterm::event::{poll, read};

            // A size or an end that came while keys were gathered.
            let mut kept = None;

            loop {
                let msg = match kept.take().or_else(|| input_of(read())) {
                    Some(Input::Bytes(first)) => Input::Bytes(super::burst::gather(first, |wait| {
                        if !poll(wait).unwrap_or(false) {
                            return None;
                        }

                        match input_of(read()) {
                            Some(Input::Bytes(more)) => Some(more),
                            None => Some(Vec::new()),
                            other => {
                                kept = other;
                                None
                            }
                        }
                    })),
                    Some(other) => other,
                    None => continue,
                };

                let closed = matches!(msg, Input::Closed);

                if tx.blocking_send(msg).is_err() || closed {
                    break;
                }
            }
        });
    }
    rx
}

/// What a console event means for the remote terminal; `None`: nothing.
#[cfg(windows)]
fn input_of(event: std::io::Result<crossterm::event::Event>) -> Option<Input> {
    use crossterm::event::{Event, KeyEventKind};

    match event {
        Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => super::keys::encode(&k).map(Input::Bytes),
        Ok(Event::Resize(c, r)) => Some(Input::Resize(c, r)),
        Ok(_) => None,
        Err(_) => Some(Input::Closed),
    }
}
