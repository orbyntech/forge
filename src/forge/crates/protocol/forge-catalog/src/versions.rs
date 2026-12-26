//! Package build strings (`17.6-1.pgdg24.04+1`, `2:7.0.15-1`, `1.26.2-1.el9`):
//! validation, ordering and how big a step an update is.
//!
//! Ordering follows the Debian algorithm (epoch, then upstream version, then
//! revision; letters before digits, `~` before everything). It also orders
//! RPM `version-release` strings and plain semver correctly for the builds
//! package repositories publish.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// A build string Forge accepts from users and nodes.
#[must_use]
pub fn valid_build(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 64
        && b.as_bytes()[0].is_ascii_alphanumeric()
        && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'~' | b':' | b'_' | b'-'))
}

fn split(v: &str) -> (u64, &str, &str) {
    let (epoch, rest) = match v.split_once(':') {
        Some((e, r)) if e.bytes().all(|b| b.is_ascii_digit()) => (e.parse().unwrap_or(0), r),
        _ => (0, v),
    };

    match rest.rsplit_once('-') {
        Some((u, r)) => (epoch, u, r),
        None => (epoch, rest, ""),
    }
}

fn order(c: u8) -> i32 {
    match c {
        b'~' => -1,
        c if c.is_ascii_alphabetic() => i32::from(c),
        0 => 0,
        c => i32::from(c) + 256,
    }
}

/// Debian's `verrevcmp` on one part.
fn cmp_part(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);

    while i < a.len() || j < b.len() {
        // Non-digit prefix.
        while (i < a.len() && !a[i].is_ascii_digit()) || (j < b.len() && !b[j].is_ascii_digit()) {
            let ac = if i < a.len() && !a[i].is_ascii_digit() { order(a[i]) } else { 0 };
            let bc = if j < b.len() && !b[j].is_ascii_digit() { order(b[j]) } else { 0 };
            if ac != bc {
                return ac.cmp(&bc);
            }

            if i < a.len() && !a[i].is_ascii_digit() {
                i += 1;
            }

            if j < b.len() && !b[j].is_ascii_digit() {
                j += 1;
            }
        }

        // Numeric run.
        while i < a.len() && a[i] == b'0' {
            i += 1;
        }

        while j < b.len() && b[j] == b'0' {
            j += 1;
        }

        let (si, sj) = (i, j);

        while i < a.len() && a[i].is_ascii_digit() {
            i += 1;
        }

        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }

        let (na, nb) = (&a[si..i], &b[sj..j]);
        match na.len().cmp(&nb.len()).then_with(|| na.cmp(nb)) {
            Ordering::Equal => {}
            o => return o,
        }
    }

    Ordering::Equal
}

/// Orders two builds.
#[must_use]
pub fn compare(a: &str, b: &str) -> Ordering {
    let (ea, ua, ra) = split(a);
    let (eb, ub, rb) = split(b);

    ea.cmp(&eb).then_with(|| cmp_part(ua, ub)).then_with(|| cmp_part(ra, rb))
}

/// The leading numeric components of the upstream version: `2:17.6-1` → [17, 6].
#[must_use]
pub fn numbers(build: &str) -> Vec<u64> {
    let (_, upstream, _) = split(build);
    upstream.split(|c: char| !c.is_ascii_digit()).take_while(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
}

/// The upstream version of a build, as people write it: `17.7` of
/// `17.7-1.pgdg24.04+1`, `29.10.2` of `5:29.10.2-1~ubuntu.24.04~noble`. An
/// exact version request is matched against this on every node.
#[must_use]
pub fn upstream(build: &str) -> &str {
    let (_, upstream, _) = split(build);

    // Repackaged sources: `1.26.0+dfsg`, `8.3.6~deb12u1`, `7.2.4+ds1`.
    let end = upstream.find(['+', '~']).unwrap_or(upstream.len());
    let (short, rest) = upstream.split_at(end);
    let part_of_version =
        rest.starts_with('+') && rest[1..].starts_with(|c: char| c.is_ascii_digit()) || is_prerelease(rest);

    if part_of_version { upstream } else { short }
}

/// Whether a build is a preview: `18~rc1`, `2.0.0-beta.2`, `1.2~alpha3`.
#[must_use]
pub fn is_prerelease(build: &str) -> bool {
    build.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphabetic()).any(|w| {
        matches!(w, "alpha" | "beta" | "rc" | "pre" | "preview" | "nightly" | "snapshot" | "dev" | "milestone")
    })
}

/// What people read as the version of an installation: the exact version
/// first, then the channel it follows (`29.10.2 (stable)`). A channel the
/// version already starts with (`17` of `17.7`) is left out. Without a
/// known version it is the channel alone.
#[must_use]
pub fn label(running: &str, installed: &str, channel: &str) -> String {
    let running = running.split_whitespace().next().unwrap_or("");
    let exact = if running.is_empty() { split(installed).1 } else { running };

    if exact.is_empty() {
        channel.to_owned()
    } else if exact.strip_prefix(channel).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit())) {
        exact.to_owned()
    } else {
        format!("{exact} ({channel})")
    }
}

/// How big an update is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateKind {
    /// Same upstream version, new package revision (security backports).
    Revision,
    Patch,
    Minor,
    Major,
}

impl UpdateKind {
    /// The name the API and alert rules use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Revision => "revision",
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
        }
    }
}

/// Classifies `from` → `to`; `None` when `to` is not newer.
#[must_use]
pub fn classify(from: &str, to: &str) -> Option<UpdateKind> {
    if compare(to, from) != Ordering::Greater {
        return None;
    }

    let (a, b) = (numbers(from), numbers(to));
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);

    Some(if at(&a, 0) != at(&b, 0) {
        UpdateKind::Major
    } else if at(&a, 1) != at(&b, 1) {
        // PostgreSQL 10+ and similar use two components: 17.6 → 17.7 is a patch.
        if a.len() == 2 && b.len() == 2 { UpdateKind::Patch } else { UpdateKind::Minor }
    } else if a != b {
        UpdateKind::Patch
    } else {
        UpdateKind::Revision
    })
}

/// How a recipe marks a version report within its output.
const REPORT: &str = "forge: versions: ";

/// What the node reports for an installation (`versions` action).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeVersions {
    /// `apt`, `dnf`, `yum`, `winget` or `manual`.
    pub manager: String,
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub installed: String,
    #[serde(default)]
    pub candidate: String,
    #[serde(default)]
    pub running: String,
    /// Kept at this build when the node's packages are upgraded outside
    /// Forge.
    #[serde(default)]
    pub held: bool,
    /// Containers: the digest of the image that runs.
    #[serde(default)]
    pub digest: String,
    /// Every build the node could install, newest first (its channel only).
    #[serde(default)]
    pub available: Vec<String>,
}

/// The builds a node could install, by channel (`available` action).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct NodeAvailable {
    pub channels: std::collections::BTreeMap<String, Vec<String>>,
}

impl NodeAvailable {
    /// Parses the last line of the recipe output. Strings that are not
    /// builds are dropped: they come from the node.
    #[must_use]
    pub fn parse(output: &str) -> Option<Self> {
        let line = output.lines().rev().find(|l| l.trim_start().starts_with('{'))?;
        let mut v: Self = serde_json::from_str(line.trim()).ok()?;
        v.channels.values_mut().for_each(|builds| builds.retain(|b| valid_build(b)));

        Some(v)
    }
}

impl NodeVersions {
    /// Parses the last report in the recipe output: its last line, or one
    /// written on the way (an install, an update that then failed).
    #[must_use]
    pub fn parse(output: &str) -> Option<Self> {
        let line = output.lines().rev().find_map(|l| {
            let l = l.trim();

            l.strip_prefix(REPORT).or_else(|| l.starts_with('{').then_some(l))
        })?;
        let mut v: Self = serde_json::from_str(line).ok()?;
        v.available.retain(|b| valid_build(b));
        let ok = |s: &str| s.is_empty() || valid_build(s) || s.len() <= 120;

        (ok(&v.installed) && ok(&v.candidate)).then_some(v)
    }

    /// The update the node's repositories offer, if any.
    #[must_use]
    pub fn update(&self) -> Option<UpdateKind> {
        if self.installed.is_empty() || self.candidate.is_empty() {
            return None;
        }

        classify(&self.installed, &self.candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_like_dpkg() {
        assert_eq!(compare("17.6-1.pgdg24.04+1", "17.7-1.pgdg24.04+1"), Ordering::Less);
        assert_eq!(compare("1:1.0", "2.0"), Ordering::Greater);
        assert_eq!(compare("1.0~rc1", "1.0"), Ordering::Less);
        assert_eq!(compare("1.10", "1.9"), Ordering::Greater);
        assert_eq!(compare("7.0.15-1", "7.0.15-1ubuntu0.1"), Ordering::Less);
        assert_eq!(compare("1.26.2-1.el9", "1.26.2-1.el9"), Ordering::Equal);
        assert_eq!(compare("5:7.2.4-1rl1~noble1", "5:7.4.1-1rl1~noble1"), Ordering::Less);
    }

    #[test]
    fn classifies_updates() {
        assert_eq!(classify("17.6-1.pgdg24.04+1", "17.7-1.pgdg24.04+1"), Some(UpdateKind::Patch));
        assert_eq!(classify("7.2.4-1", "7.4.1-1"), Some(UpdateKind::Minor));
        assert_eq!(classify("7.2.4-1", "7.2.5-1"), Some(UpdateKind::Patch));
        assert_eq!(classify("1.24.0-2", "1.24.0-2ubuntu0.1"), Some(UpdateKind::Revision));
        assert_eq!(classify("16.4-1", "17.0-1"), Some(UpdateKind::Major));
        assert_eq!(classify("17.7-1", "17.6-1"), None);
    }

    #[test]
    fn a_label_shows_the_exact_version_first() {
        assert_eq!(label("29.10.2", "5:29.10.2-1~ubuntu.24.04~noble", "stable"), "29.10.2 (stable)");
        assert_eq!(label("", "5:29.10.2-1~ubuntu.24.04~noble", "stable"), "29.10.2 (stable)");
        assert_eq!(label("17.7 (Ubuntu 17.7-1.pgdg24.04+1)", "17.7-1.pgdg24.04+1", "17"), "17.7");
        assert_eq!(label("80.1", "", "8"), "80.1 (8)");
        assert_eq!(label("", "", "stable"), "stable");
    }

    #[test]
    fn upstream_versions_are_what_people_write() {
        for (build, version) in [
            ("17.7-1.pgdg24.04+1", "17.7"),
            ("5:29.10.2-1~ubuntu.24.04~noble", "29.10.2"),
            ("1.26.0+dfsg-2", "1.26.0"),
            ("21.0.5.0.0+11-0", "21.0.5.0.0+11"),
            ("18~rc1-1.pgdg12+1", "18~rc1"),
            ("6:7.4.1-1rl1~noble1", "7.4.1"),
            ("1.25.4", "1.25.4"),
        ] {
            assert_eq!(upstream(build), version, "{build}");
        }

        assert!(is_prerelease("18~rc1-1") && is_prerelease("2.0.0-beta.2"));
        assert!(!is_prerelease("5:29.10.2-1~ubuntu.24.04~noble") && !is_prerelease("8.3.6-0ubuntu0.24.04.5"));
    }

    #[test]
    fn a_node_list_keeps_only_builds() {
        let v =
            NodeAvailable::parse("x\n{\"manager\":\"apt\",\"channels\":{\"17\":[\"17.7-1\",\"$(reboot)\"],\"16\":[]}}")
                .unwrap();
        assert_eq!(v.channels["17"], ["17.7-1"]);
        assert!(v.channels["16"].is_empty());
    }

    #[test]
    fn validates_builds() {
        assert!(valid_build("2:17.6-1.pgdg24.04+1"));
        assert!(valid_build("1.0~rc1"));
        assert!(!valid_build("1.0; rm -rf /"));
        assert!(!valid_build("-1"));
        assert!(!valid_build(""));
    }

    #[test]
    fn parses_node_output() {
        let out = "forge: refreshing\n{\"manager\":\"apt\",\"package\":\"postgresql-17\",\"installed\":\"17.6-1\",\"candidate\":\"17.7-1\",\"running\":\"17.6 (Ubuntu 17.6-1)\"}\n";
        let v = NodeVersions::parse(out).unwrap();
        assert_eq!(v.candidate, "17.7-1");
        assert_eq!(v.update(), Some(UpdateKind::Patch));
        assert_eq!(NodeVersions::parse("{\"manager\":\"manual\"}").unwrap().update(), None);
    }
}
