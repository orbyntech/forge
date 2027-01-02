//! Container image tags as versions: `17.7-alpine3.22`, `v1.2.3-rc.1`,
//! `2022-CU21-ubuntu-22.04`. A tag has a numeric version, a variant (the
//! image flavour, which an update keeps) and perhaps a pre-release or CPU
//! architecture mark. Names without a version (`latest`, `main`) are not
//! versions.

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::versions::UpdateKind;

/// Name parts that mark a build that is not a release.
const PRE_RELEASE: &[&str] = &[
    "alpha",
    "beta",
    "rc",
    "pre",
    "preview",
    "dev",
    "nightly",
    "snapshot",
    "canary",
    "edge",
    "test",
    "testing",
    "next",
    "ea",
    "milestone",
    "unstable",
    "ctp",
];

/// Name parts that select one CPU architecture of a multi-platform image.
const ARCHITECTURES: &[&str] = &[
    "amd64", "x86_64", "x64", "386", "i386", "arm", "arm32v5", "arm32v6", "arm32v7", "armv6", "armv7", "arm64",
    "arm64v8", "aarch64", "ppc64le", "s390x", "riscv64", "mips64le",
];

/// The Debian and Ubuntu releases images are named after, and other bases:
/// a base with a new number is still the same variant.
fn variant_family(part: &str) -> String {
    part.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_owned()
}

/// A tag that names a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagVersion {
    pub tag: String,
    /// `17.7` → [17, 7]; a date tag such as `RELEASE.2025-…` has none.
    pub numbers: Vec<u64>,
    /// SQL Server's cumulative update and security release (`CU21-GDR2`).
    update: (u64, u64),
    /// `alpine`, `ubuntu` or empty: what an update keeps.
    pub variant: String,
    /// The variant with its own number (`alpine3.22`), for ordering.
    base: String,
    pub prerelease: bool,
    /// The pre-release part in order (`rc.5` before `rc.10`).
    pre: String,
    /// The tag picks one CPU architecture.
    pub single_arch: bool,
}

/// `cu21` → 21 for the prefix `cu`.
fn numbered(part: &str, prefix: &str) -> Option<u64> {
    part.strip_prefix(prefix).filter(|n| !n.is_empty()).and_then(|n| n.parse().ok())
}

/// Whether `part` is a pre-release mark, with or without a number (`rc.5`,
/// `beta2`), and not a longer word that starts like one (`devenv`).
fn is_pre(part: &str) -> bool {
    let word = part.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');

    PRE_RELEASE.contains(&word)
}

impl TagVersion {
    /// Reads `tag`; `None` when it does not start with a version number.
    #[must_use]
    pub fn parse(tag: &str) -> Option<Self> {
        let lower = tag.to_ascii_lowercase();
        let body = lower.strip_prefix('v').filter(|r| r.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(&lower);
        let mut parts = body.split(['-', '_']);
        let first = parts.next()?;

        // `18rc1` and `3.0beta2` glue the mark to the number.
        let split = first.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(first.len());
        let (number, glued) = first.split_at(split);
        let numbers: Vec<u64> =
            number.split('.').filter(|n| !n.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;

        if numbers.is_empty() || (!glued.is_empty() && !is_pre(glued)) {
            return None;
        }

        let mut out = Self {
            tag: tag.to_owned(),
            numbers,
            update: (0, 0),
            variant: String::new(),
            base: String::new(),
            prerelease: !glued.is_empty(),
            pre: glued.to_owned(),
            single_arch: false,
        };
        let mut variant: Vec<String> = Vec::new();
        let mut base: Vec<&str> = Vec::new();

        for part in parts.filter(|p| !p.is_empty()) {
            if ARCHITECTURES.contains(&part) {
                out.single_arch = true;
            } else if is_pre(part) {
                out.prerelease = true;
                part.clone_into(&mut out.pre);
            } else if let Some(n) = numbered(part, "cu") {
                out.update.0 = n;
            } else if let Some(n) = numbered(part, "gdr") {
                out.update.1 = n;
            } else if part != "rtm" {
                let family = variant_family(part);

                if !family.is_empty() {
                    variant.push(family);
                }

                base.push(part);
            }
        }

        out.variant = variant.join("-");
        out.base = base.join("-");

        Some(out)
    }

    /// Whether this is version `line` or a version of that line: `17.7` of
    /// `17`, `2022-CU21` of `2022`.
    #[must_use]
    pub fn is_of_line(&self, line: &str) -> bool {
        let wanted: Vec<u64> = line.split('.').map_while(|n| n.parse().ok()).collect();

        !wanted.is_empty() && self.numbers.starts_with(&wanted)
    }

    /// The same product version, ignoring the base image's own number.
    fn version_key(&self) -> (&[u64], (u64, u64), &str) {
        (&self.numbers, self.update, &self.pre)
    }

    /// Orders by version, then releases after their pre-releases, then by
    /// the base image's number.
    #[must_use]
    pub fn cmp_version(&self, other: &Self) -> Ordering {
        self.numbers
            .cmp(&other.numbers)
            .then_with(|| other.prerelease.cmp(&self.prerelease))
            .then_with(|| self.update.cmp(&other.update))
            .then_with(|| crate::versions::compare(&self.pre, &other.pre))
            .then_with(|| crate::versions::compare(&self.base, &other.base))
    }
}

/// How big the step from tag `from` to `to` is; `None` when `to` is not
/// newer. A cumulative update of SQL Server is a patch.
#[must_use]
pub fn classify(from: &TagVersion, to: &TagVersion) -> Option<UpdateKind> {
    if to.cmp_version(from) != Ordering::Greater {
        return None;
    }

    let at = |v: &TagVersion, i: usize| v.numbers.get(i).copied().unwrap_or(0);

    Some(if at(from, 0) != at(to, 0) {
        UpdateKind::Major
    } else if from.numbers == to.numbers && from.version_key() == to.version_key() {
        UpdateKind::Revision
    } else if at(from, 1) != at(to, 1) && (from.numbers.len() > 2 || to.numbers.len() > 2) {
        UpdateKind::Minor
    } else {
        UpdateKind::Patch
    })
}

/// What to show of an image's tags.
#[derive(Debug, Clone, Copy, Default)]
pub struct TagFilter<'a> {
    pub prereleases: bool,
    /// Keep one variant only (`""`: the plain image); `None` keeps all.
    pub variant: Option<&'a str>,
}

/// The exact versions among `tags`, newest first. Tags that move are left
/// out: names without a version, and short forms such as `17` when `17.7`
/// exists in the same variant. So are single-architecture copies.
#[must_use]
pub fn exact_versions<'a>(tags: impl IntoIterator<Item = &'a str>, filter: TagFilter<'_>) -> Vec<TagVersion> {
    let mut all: Vec<TagVersion> = tags.into_iter().filter_map(TagVersion::parse).filter(|t| !t.single_arch).collect();

    // Every shorter form of a longer version of the same variant.
    let mut short: HashSet<(String, Vec<u64>)> = HashSet::new();

    for t in &all {
        for n in 1..t.numbers.len() {
            short.insert((t.variant.clone(), t.numbers[..n].to_vec()));
        }
    }

    all.retain(|t| {
        (filter.prereleases || !t.prerelease)
            && filter.variant.is_none_or(|v| t.variant == v)
            && (t.update != (0, 0) || !short.contains(&(t.variant.clone(), t.numbers.clone())))
    });
    all.sort_by(|a, b| b.cmp_version(a).then_with(|| a.variant.cmp(&b.variant)).then_with(|| a.tag.cmp(&b.tag)));

    all
}

/// The newest release that `current` can move to without changing variant
/// or, with `line`, leaving that line. `None` when `current` is the newest.
#[must_use]
pub fn newest_after(current: &TagVersion, versions: &[TagVersion], line: Option<&str>) -> Option<TagVersion> {
    versions
        .iter()
        .filter(|v| v.variant == current.variant && !v.prerelease && line.is_none_or(|l| v.is_of_line(l)))
        .max_by(|a, b| a.cmp_version(b))
        .filter(|v| v.version_key() != current.version_key() && v.cmp_version(current) == Ordering::Greater)
        .cloned()
}

#[cfg(test)]
mod tests;
