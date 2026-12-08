//! Durations in a deployment document: seconds written as `90`, `"30s"` or `"5m"`.

use serde::{Deserialize, Deserializer, Serialize};

// ---- durations --------------------------------------------------------------------

/// A duration in seconds, written as `90`, `"30s"`, `"5m"`, `"2h"` or `"1d"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(transparent)]
pub struct Secs(pub u64);

impl Secs {
    /// Parses `"30s"`, `"5m"`, `"2h"`, `"1d"` or plain seconds.
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let (num, mult) = match s.char_indices().last() {
            Some((i, 's')) => (&s[..i], 1),
            Some((i, 'm')) => (&s[..i], 60),
            Some((i, 'h')) => (&s[..i], 3_600),
            Some((i, 'd')) => (&s[..i], 86_400),
            _ => (s, 1),
        };

        let n: u64 = num.trim().parse().map_err(|_| format!("`{s}` is not a duration (use 30s, 5m, 2h or 1d)"))?;

        n.checked_mul(mult).map(Self).ok_or_else(|| format!("`{s}` is too long"))
    }
}

impl<'de> Deserialize<'de> for Secs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            N(u64),
            S(String),
        }
        match Raw::deserialize(d)? {
            Raw::N(n) => Ok(Self(n)),
            Raw::S(s) => Self::parse(&s).map_err(serde::de::Error::custom),
        }
    }
}
