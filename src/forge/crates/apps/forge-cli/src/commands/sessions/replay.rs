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

use super::pace::{self, Part};

const POLICY: &str = "/api/v1/remote-access/recordings";
/// How long one picture stays.
const PICTURE: Duration = Duration::from_millis(20);
/// Colours, cursor and screen as they were, however the recording ended.
const AS_BEFORE: &str = "\x1b[0m\x1b[?25h\x1b[?1049l\x1b[?2004l\x1b[?1000l\r\n";

#[derive(Args, Debug)]
pub struct ReplayArgs {
    /// The session (id); `forge sessions history` lists them.
    session: String,
    /// Write the recording to a file (asciicast v2) instead of playing it.
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,
    /// Print everything it showed as plain text, without playing it.
    #[arg(long, conflicts_with_all = ["file", "speed", "real_time"])]
    text: bool,
    /// How many times faster it plays.
    #[arg(long, default_value_t = 1.0, value_name = "N")]
    speed: f64,
    /// As fast as it happened, with every pause. Without it, every session
    /// plays at the same pace, about 3 lines a second.
    #[arg(long)]
    real_time: bool,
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

    let shown = pace::parts(&cast);
    let mut screen = std::io::stdout();

    if a.text {
        return Ok(screen.write_all(plain_text(shown).as_bytes())?);
    }

    let shown = if a.real_time { shown } else { pace::even(shown) };

    play(shown, a.speed, &mut screen).await?;
    screen.write_all(AS_BEFORE.as_bytes())?;

    Ok(())
}

/// Writes each part when its time has come.
async fn play(shown: Vec<Part>, speed: f64, screen: &mut impl std::io::Write) -> Result<()> {
    // Pictures at a fixed rate, not a sleep before each part: a sleep may take
    // longer than asked (16 ms at least on Windows), and thousands add up.
    let mut pictures = tokio::time::interval(PICTURE);
    let started = pictures.tick().await;
    let mut now = Duration::ZERO;

    for Part { at, text } in shown {
        let due = Duration::from_secs_f64(at / speed);

        while now < due {
            screen.flush()?;
            now = pictures.tick().await - started;
        }

        screen.write_all(text.as_bytes())?;
    }

    screen.flush()?;

    Ok(())
}

/// The text without colours and other escape sequences, for a file or `grep`.
fn plain_text(shown: Vec<Part>) -> String {
    let all: String = shown.into_iter().map(|p| p.text).collect();
    let text = anstream::adapter::strip_str(&all).to_string();

    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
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

    #[tokio::test]
    async fn many_small_parts_play_on_time() {
        // Half a second in 5,000 parts; at double speed, half of that.
        let shown = (1..=5_000).map(|n| Part { at: f64::from(n) / 10_000.0, text: "x".into() }).collect();
        let (mut screen, started) = (Vec::new(), std::time::Instant::now());
        play(shown, 2.0, &mut screen).await.unwrap();

        assert_eq!(screen.len(), 5_000);

        // A sleep for each part would take 5 seconds at least.
        assert!((250..2_500).contains(&started.elapsed().as_millis()), "{:?}", started.elapsed());
    }

    #[test]
    fn text_has_no_escape_sequences() {
        let cast = concat!(
            "{\"version\":2}\n",
            r#"[0.1,"o","\u001b[32m$ \u001b[0mls\r\n"]"#,
            "\n",
            r#"[0.2,"o","a\u0007\u001b]0;title\u0007 b\r\n"]"#
        );

        assert_eq!(plain_text(pace::parts(cast)), "$ ls\na b\n");
    }
}
