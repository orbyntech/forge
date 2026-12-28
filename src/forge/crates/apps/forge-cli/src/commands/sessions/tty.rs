//! The local terminal: raw mode, its size and the keyboard input task.

use crate::error::{CliError, Exit, Result};

/// The console sends keys as an xterm does (`ENABLE_VIRTUAL_TERMINAL_INPUT`).
#[cfg(windows)]
const TERMINAL_INPUT: u32 = 0x200;

/// The left or the right Ctrl key is held down.
#[cfg(windows)]
const CTRL: u32 = 0x8 | 0x4;

/// Restores the terminal when dropped (also on errors and panics).
pub(super) struct RawMode {
    /// The console's input mode from before.
    #[cfg(windows)]
    before: u32,
}

impl RawMode {
    pub(super) fn enable() -> Result<Self> {
        Self::start().map_err(|e| CliError::new(Exit::General, format!("raw mode: {e}")))
    }

    #[cfg(not(windows))]
    fn start() -> std::io::Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        Ok(Self {})
    }

    #[cfg(windows)]
    fn start() -> std::io::Result<Self> {
        let console = input_mode()?;

        // Made first, so that dropping it restores the mode after an error.
        let raw = Self { before: console.mode()? };
        crossterm::terminal::enable_raw_mode()?;
        console.set_mode(console.mode()? | TERMINAL_INPUT)?;

        Ok(raw)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        let _ = crossterm::terminal::disable_raw_mode();
        #[cfg(windows)]
        let _ = input_mode().and_then(|c| c.set_mode(self.before));
    }
}

#[cfg(windows)]
fn input_mode() -> std::io::Result<crossterm_winapi::ConsoleMode> {
    Ok(crossterm_winapi::Handle::current_in_handle()?.into())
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

/// Reads the local terminal, which must be in [`RawMode`]: what it sends,
/// exact and including pastes, and its size when that changes.
pub(super) fn spawn_input() -> tokio::sync::mpsc::Receiver<Input> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    #[cfg(not(windows))]
    tokio::spawn(read_stdin(tx.clone()));
    #[cfg(windows)]
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            // An error means that the console is gone.
            let _ = read_console(&tx);
            let _ = tx.blocking_send(Input::Closed);
        });
    }
    tokio::spawn(watch_size(tx));

    rx
}

#[cfg(not(windows))]
async fn read_stdin(tx: tokio::sync::mpsc::Sender<Input>) {
    use tokio::io::AsyncReadExt as _;

    let mut stdin = tokio::io::stdin();
    let mut buf = vec![0u8; 8192];

    loop {
        match stdin.read(&mut buf).await {
            Ok(0) | Err(_) => {
                let _ = tx.send(Input::Closed).await;
                break;
            }
            Ok(n) => {
                if tx.send(Input::Bytes(buf[..n].to_vec())).await.is_err() {
                    break;
                }
            }
        }
    }
}

async fn watch_size(tx: tokio::sync::mpsc::Sender<Input>) {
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
}

/// Sends what the console reads until nobody listens; keys that came
/// together are sent together.
#[cfg(windows)]
fn read_console(tx: &tokio::sync::mpsc::Sender<Input>) -> std::io::Result<()> {
    let console = crossterm_winapi::Console::from(crossterm_winapi::Handle::current_in_handle()?);
    let mut keys = super::console::Decoder::default();

    loop {
        let first = keys_of(&mut keys, &console.read_single_input_event()?);

        if first.is_empty() {
            continue;
        }

        let input = super::burst::gather(first, |wait| {
            // An error comes again with the next read, which reports it.
            let ready = wait_for_input(&console, wait).unwrap_or(false);
            let event = if ready { console.read_single_input_event().ok() } else { None };

            event.map(|e| keys_of(&mut keys, &e))
        });

        if tx.blocking_send(Input::Bytes(input)).is_err() {
            return Ok(());
        }
    }
}

#[cfg(windows)]
fn keys_of(keys: &mut super::console::Decoder, event: &crossterm_winapi::InputRecord) -> Vec<u8> {
    let crossterm_winapi::InputRecord::KeyEvent(k) = event else { return Vec::new() };

    keys.bytes(super::console::KeyRecord {
        down: k.key_down,
        code: k.virtual_key_code,
        unit: k.u_char,
        ctrl: k.control_key_state.has_state(CTRL),
        repeat: k.repeat_count,
    })
}

/// Whether the console has input within `wait`.
#[cfg(windows)]
fn wait_for_input(console: &crossterm_winapi::Console, wait: std::time::Duration) -> std::io::Result<bool> {
    const STEP: std::time::Duration = std::time::Duration::from_millis(5);
    let mut left = wait;

    loop {
        if console.number_of_console_input_events()? > 0 {
            return Ok(true);
        }

        if left.is_zero() {
            return Ok(false);
        }

        std::thread::sleep(left.min(STEP));
        left = left.saturating_sub(STEP);
    }
}
