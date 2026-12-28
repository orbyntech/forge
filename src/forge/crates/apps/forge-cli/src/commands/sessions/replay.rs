//! `forge sessions replay` and `forge sessions recordings` (D-337).

use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Args, ValueEnum};
use forge_api_types::remote_rules::{RecordingPolicy, RecordingSettings};
use forge_core::terminal_recordings::RecordWhere;
use serde::Deserialize as _;

use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::support::lookup::enc;

const POLICY: &str = "/api/v1/remote-access/recordings";
/// Longer pauses are cut to this.
const LONGEST_PAUSE: f64 = 2.0;
/// Colours, cursor and screen as they were, however the recording ended.
const AS_BEFORE: &str = "\x1b[0m\x1b[?25h\x1b[?1049l\x1b[?2004l\x1b[?1000l\r\n";

#[derive(Args, Debug)]
pub struct ReplayArgs {
    /// The session (id); `forge sessions history` lists them.
    session: String,
    /// Write the recording to a file (asciicast v2) instead of playing it.
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,
    /// How many times faster it plays.
    #[arg(long, default_value_t = 1.0, value_name = "N")]
    speed: f64,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Where {
    /// No shell.
    Nowhere,
    /// Shells on nodes with something of a protected environment.
    Protected,
    /// Every shell.
    Everywhere,
}

impl From<Where> for RecordWhere {
    fn from(w: Where) -> Self {
        match w {
            Where::Nowhere => Self::Nowhere,
            Where::Protected => Self::Protected,
            Where::Everywhere => Self::Everywhere,
        }
    }
}

#[derive(Args, Debug)]
pub struct RecordingsArgs {
    /// Which shells are recorded.
    #[arg(long, value_enum)]
    record: Option<Where>,
    /// Days a recording is kept, 1 to 365.
    #[arg(long, value_name = "N")]
    keep_days: Option<u32>,
    /// Whether a shell that cannot be recorded is refused.
    #[arg(long, value_name = "true|false")]
    required: Option<bool>,
    /// The space all recordings may take, in GB, 1 to 10000. The oldest are
    /// deleted to make room.
    #[arg(long, value_name = "N")]
    max_gb: Option<u32>,
}

/// What a recording shows, with the pause before it in seconds.
fn events(cast: &str) -> impl Iterator<Item = (f64, String)> {
    let mut last = 0.0;

    // The first line is the header.
    cast.lines().skip(1).filter_map(move |l| {
        let (at, kind, data): (f64, String, String) = serde_json::from_str(l).ok()?;

        if kind != "o" {
            return None;
        }

        let pause = (at - last).clamp(0.0, LONGEST_PAUSE);
        last = at;

        Some((pause, data))
    })
}

pub(super) async fn replay(api: &mut Api, a: ReplayArgs) -> Result<()> {
    if !(0.1..=1_000.0).contains(&a.speed) {
        return Err(CliError::usage("--speed: 0.1 to 1000"));
    }

    let path = format!("/api/v1/command-log/sessions/{}/recording", enc(&a.session));
    let answer = api.send(reqwest::Method::GET, &path, None).await?;
    let cast = answer.text().await.map_err(|e| CliError::new(Exit::Transport, e.to_string()))?;

    if let Some(file) = a.file {
        crate::ctx::create_private(&file)?.write_all(cast.as_bytes())?;
        crate::errln!("Wrote {}.", file.display());

        return Ok(());
    }

    let mut screen = std::io::stdout();

    for (pause, data) in events(&cast) {
        tokio::time::sleep(Duration::from_secs_f64(pause / a.speed)).await;
        screen.write_all(data.as_bytes())?;
        screen.flush()?;
    }

    screen.write_all(AS_BEFORE.as_bytes())?;

    Ok(())
}

pub(super) async fn recordings(g: &Global, api: &mut Api, a: RecordingsArgs) -> Result<()> {
    let mut v = api.get(POLICY).await?;

    if a.record.is_some() || a.keep_days.is_some() || a.required.is_some() || a.max_gb.is_some() {
        let now = RecordingSettings::deserialize(&v)?;
        let new = RecordingPolicy {
            record: a.record.map_or(now.record, Into::into),
            keep_days: a.keep_days.unwrap_or(now.keep_days),
            required: a.required.unwrap_or(now.required),
            max_gb: a.max_gb.or(now.max_gb),
        };
        v = api.put_json(POLICY, &serde_json::to_value(new)?).await?;
    }

    out::result(g.output, &v, None);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_pauses_are_cut_and_sizes_left_out() {
        let cast =
            "{\"version\":2}\n[0.5,\"o\",\"a\"]\n[1.0,\"r\",\"80x24\"]\n[100.0,\"o\",\"b\"]\n[100.5,\"o\",\"c\"]\n";
        let got: Vec<_> = events(cast).collect();

        assert_eq!(got, vec![(0.5, "a".into()), (LONGEST_PAUSE, "b".into()), (0.5, "c".into())]);
    }
}
