//! Output formats and the colour, pager and time-zone settings decided once at start-up.

use std::io::IsTerminal;
use std::sync::OnceLock;

use clap::ValueEnum;

use super::datetime;

pub const SCHEMA: &str = "forge.cli/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum Format {
    /// Tables and key/value views for people.
    #[default]
    Table,
    /// The JSON envelope (pretty on a terminal, compact when piped).
    Json,
    /// The same envelope as YAML.
    Yaml,
    /// The same envelope as XML.
    Xml,
}

impl Format {
    /// A machine-readable document format (one document on stdout).
    #[must_use]
    pub fn is_machine(self) -> bool {
        self != Self::Table
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum ColorChoice {
    /// Colour on a terminal, unless `NO_COLOR` is set.
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Settings {
    pub(super) color_out: bool,
    pub(super) color_err: bool,
    pub(super) pager: bool,
    pub(super) offset: Option<time::UtcOffset>,
}

pub(super) static SETTINGS: OnceLock<Settings> = OnceLock::new();
pub(super) static OFFSET: OnceLock<Option<time::UtcOffset>> = OnceLock::new();

/// Minutes the local clock is ahead of UTC; 0 when it cannot be read, as
/// times are then printed in UTC too.
pub fn local_offset_minutes() -> i16 {
    settings().offset.map_or(0, time::UtcOffset::whole_minutes)
}

/// Reads the local UTC offset. Call before any other thread starts (on Unix
/// the offset can only be read safely while the process is single-threaded).
pub fn capture_local_offset() {
    let _ = OFFSET.set(time::UtcOffset::current_local_offset().ok());
}

pub(super) fn settings() -> Settings {
    *SETTINGS.get_or_init(|| Settings {
        color_out: false,
        color_err: false,
        pager: false,
        offset: OFFSET.get().copied().flatten(),
    })
}

/// Epoch milliseconds as a local date-time with its zone (see [`datetime`]).
#[must_use]
pub fn local_datetime(ms: i64) -> String {
    datetime(ms, settings().offset).unwrap_or_else(|| ms.to_string())
}

/// Decides colour and paging once, from the global flags.
pub fn init(fmt: Format, color: ColorChoice, no_pager: bool) {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let dumb = std::env::var("TERM").is_ok_and(|t| t == "dumb");

    let want = |tty: bool| match color {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => tty && !no_color && !dumb,
    };

    let human = !fmt.is_machine();

    let s = Settings {
        color_out: human && want(std::io::stdout().is_terminal()),
        color_err: want(std::io::stderr().is_terminal()),
        pager: human && !no_pager && std::io::stdout().is_terminal() && std::io::stdin().is_terminal(),
        offset: OFFSET.get().copied().flatten(),
    };

    #[cfg(windows)]
    if s.color_out || s.color_err {
        let _ = anstyle_query::windows::enable_ansi_colors();
    }
    let _ = SETTINGS.set(s);
}
