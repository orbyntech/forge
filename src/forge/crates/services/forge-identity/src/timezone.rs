//! The time zone emails show times in (D-304), set by a platform
//! administrator.
//!
//! One runtime setting ([`SETTING_KEY`]) holds an IANA name; without it
//! emails show UTC only. The zone data is part of the program, so every node
//! and platform knows the same zones.

use std::sync::{Arc, PoisonError, RwLock};

use forge_core::ports::SettingsRepository;
use forge_core::shown_time::{ShortTime, ShownTime, utc};
use forge_core::{DomainError, DomainResult, Timestamp};
use jiff::tz::TimeZone;
use serde::Serialize;

/// The instance setting. Under `server.`, so the generic settings editor
/// refuses it.
pub const SETTING_KEY: &str = "server.timezone";
/// Audit action of a change.
pub const AUDIT_UPDATE: &str = "server.timezone.update";
/// Audit action of going back to UTC.
pub const AUDIT_CLEAR: &str = "server.timezone.clear";

const UTC: &str = "UTC";

/// The time zone as an administrator sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct TimezoneView {
    /// The IANA name, such as `Europe/Amsterdam`; `UTC` unless set.
    pub name: String,
    /// The time of this answer, as an email shows it.
    pub example: String,
}

/// Why a change was refused.
#[derive(Debug, thiserror::Error)]
pub enum TimezoneError {
    #[error("not a time zone Forge knows; use an IANA name such as `Europe/Amsterdam`")]
    Unknown,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// The time zone in effect. Cheap to clone: clones share the value.
#[derive(Debug, Clone)]
pub struct Timezone {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    settings: Arc<dyn SettingsRepository>,
    /// `None`: UTC only.
    zone: RwLock<Option<TimeZone>>,
}

/// The zone called `name` (in any letter case); `None` for UTC itself.
fn parse(name: &str) -> Result<Option<TimeZone>, TimezoneError> {
    let name = name.trim();

    if name.eq_ignore_ascii_case(UTC) {
        return Ok(None);
    }

    let zone = TimeZone::get(name).map_err(|_| TimezoneError::Unknown)?;

    // Only a named zone can be stored and shown.
    if zone.iana_name().is_none() {
        return Err(TimezoneError::Unknown);
    }

    Ok(Some(zone))
}

fn name_of(zone: Option<&TimeZone>) -> &str {
    zone.and_then(TimeZone::iana_name).unwrap_or(UTC)
}

impl Timezone {
    /// Reads the stored zone. One that is not known is ignored with a
    /// warning: UTC applies.
    pub async fn load(settings: Arc<dyn SettingsRepository>) -> DomainResult<Self> {
        let zone = match settings.get_setting(SETTING_KEY).await?.map(|v| parse(&v)) {
            Some(Ok(z)) => z,
            Some(Err(e)) => {
                tracing::warn!(key = SETTING_KEY, error = %e, "ignoring the stored time zone");
                None
            }
            None => None,
        };

        Ok(Self { inner: Arc::new(Inner { settings, zone: RwLock::new(zone) }) })
    }

    fn zone(&self) -> Option<TimeZone> {
        self.inner.zone.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The zone in effect, with `now` as an example.
    #[must_use]
    pub fn view(&self, now: Timestamp) -> TimezoneView {
        TimezoneView { name: name_of(self.zone().as_ref()).to_owned(), example: self.show(now) }
    }

    /// Stores and applies a zone; `UTC` removes the setting. Store first,
    /// then memory: a failed write leaves both unchanged.
    pub async fn set(&self, name: &str, now: Timestamp) -> Result<TimezoneView, TimezoneError> {
        let zone = parse(name)?;

        match &zone {
            Some(z) => self.inner.settings.put_setting(SETTING_KEY, name_of(Some(z)), now).await?,
            None => {
                self.inner.settings.delete_setting(SETTING_KEY).await?;
            }
        }

        *self.inner.zone.write().unwrap_or_else(PoisonError::into_inner) = zone;

        Ok(self.view(now))
    }

    /// Back to UTC.
    pub async fn clear(&self, now: Timestamp) -> Result<TimezoneView, TimezoneError> {
        self.set(UTC, now).await
    }
}

impl ShownTime for Timezone {
    /// `2025-11-16 14:30:00 Asia/Karachi (UTC+05:00) · 2025-11-16 09:30:00 UTC`.
    fn show(&self, at: Timestamp) -> String {
        let utc = utc(at);
        let Some(zone) = self.zone() else { return utc };

        // Outside the years a calendar covers: UTC still says when.
        let Ok(t) = jiff::Timestamp::from_millisecond(at.0) else { return utc };
        let local = t.to_zoned(zone.clone()).strftime("%Y-%m-%d %H:%M:%S").to_string();
        let offset = t.to_zoned(zone.clone()).strftime("%:z").to_string();

        format!("{local} {} (UTC{offset}) \u{b7} {utc}", name_of(Some(&zone)))
    }

    fn short(&self, at: Timestamp) -> ShortTime {
        let zoned = self.zone().zip(jiff::Timestamp::from_millisecond(at.0).ok()).map(|(z, t)| t.to_zoned(z));

        match zoned {
            Some(t) => ShortTime { day: t.strftime("%-d %b").to_string(), clock: t.strftime("%H:%M").to_string() },
            None => ShortTime::utc(at),
        }
    }

    fn zone_name(&self) -> String {
        name_of(self.zone().as_ref()).to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Timestamp = Timestamp(1_763_285_400_000);
    /// 2026-07-01T09:30:00Z
    const SUMMER: Timestamp = Timestamp(1_782_898_200_000);

    #[tokio::test]
    async fn times_show_the_zone_and_utc() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(forge_store::Store::open_sqlite(&dir.path().join("t.db")).await.unwrap());
        let tz = Timezone::load(store.clone()).await.unwrap();
        assert_eq!((tz.view(AT).name.as_str(), tz.show(AT).as_str()), ("UTC", "2025-11-16 09:30:00 UTC"));

        let v = tz.set(" asia/karachi ", AT).await.unwrap();
        assert_eq!(v.name, "Asia/Karachi", "the zone's own spelling is stored");
        assert_eq!(v.example, "2025-11-16 14:30:00 Asia/Karachi (UTC+05:00) \u{b7} 2025-11-16 09:30:00 UTC");

        assert_eq!((tz.short(AT).day.as_str(), tz.short(AT).clock.as_str()), ("16 Nov", "14:30"));
        assert_eq!(tz.zone_name(), "Asia/Karachi");

        // Daylight saving follows the date shown, not today's.
        tz.set("Europe/Amsterdam", AT).await.unwrap();
        assert!(tz.show(AT).starts_with("2025-11-16 10:30:00 Europe/Amsterdam (UTC+01:00) \u{b7} "));
        assert!(tz.show(SUMMER).starts_with("2026-07-01 11:30:00 Europe/Amsterdam (UTC+02:00) \u{b7} "));
        assert_eq!(tz.show(Timestamp(i64::MAX)), utc(Timestamp(i64::MAX)));

        // Kept over a restart; a refused name changes nothing.
        for bad in ["", "Mars/Base", "+05:00", "../etc/passwd"] {
            assert!(tz.set(bad, AT).await.is_err(), "{bad}");
        }

        assert_eq!(Timezone::load(store.clone()).await.unwrap().view(AT).name, "Europe/Amsterdam");
        assert_eq!(tz.clear(AT).await.unwrap().name, "UTC");
        assert_eq!(store.get_setting(SETTING_KEY).await.unwrap(), None);

        store.put_setting(SETTING_KEY, "Mars/Base", AT).await.unwrap();
        assert_eq!(Timezone::load(store).await.unwrap().view(AT).name, "UTC");
    }
}
