//! The package-updates list: one row per installation that came from a
//! package repository, with the vendor's release line.

use std::collections::BTreeMap;

use forge_catalog::versions::{UpdateKind, numbers};
use forge_core::model::{Installation, PackageRelease, PackageVersions};
use forge_core::package_versions::UpdateNotice;
use forge_core::{InstallationId, ServerId, Timestamp};
use serde::Serialize;

/// The vendor release line an installation belongs to.
#[derive(Debug, Clone, Serialize)]
pub struct Upstream {
    pub line: String,
    pub latest: String,
    pub lts: bool,
    pub eol: Option<String>,
    pub support_until: Option<String>,
    /// The newest line the vendor ships, and whether it is LTS.
    pub newest_line: Option<String>,
    /// The vendor's latest is newer than anything this node's repositories offer.
    pub ahead_of_node: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateRow {
    pub installation_id: InstallationId,
    pub server_id: ServerId,
    pub package: String,
    pub name: &'static str,
    /// The release line chosen at install (`17`, `distro`, …).
    pub line: String,
    pub status: String,
    pub state: Option<String>,
    pub manager: String,
    pub os_package: String,
    pub installed: String,
    pub candidate: String,
    pub running: String,
    pub checked_at: Option<Timestamp>,
    /// Size of the update the node offers (`None`: up to date).
    pub kind: Option<UpdateKind>,
    /// Kept at this build when the node's packages are upgraded elsewhere.
    pub held: bool,
    /// Somebody skipped this update or put it off.
    pub quiet: bool,
    pub skipped: Option<String>,
    pub snoozed_until: Option<Timestamp>,
    /// The build before the last update, where going back is safe.
    pub previous: Option<String>,
    /// The update converts data: it asks for a plan and a backup.
    pub needs_migration: bool,
    pub update_policy: forge_core::model::UpdatePolicy,
    pub release_notes: &'static str,
    pub upstream: Option<Upstream>,
}

/// Finds the vendor line for an installation: its catalog line (`17`,
/// `8.3`), else the line of the installed build (`7.2` or `7`).
pub(super) fn line_for<'a>(
    releases: &'a [PackageRelease],
    catalog_line: &str,
    installed: &str,
) -> Option<&'a PackageRelease> {
    if let Some(r) = releases.iter().find(|r| r.line == catalog_line) {
        return Some(r);
    }

    let n = numbers(installed);
    let two = n.iter().take(2).map(u64::to_string).collect::<Vec<_>>().join(".");
    let one = n.first().map(u64::to_string).unwrap_or_default();

    releases.iter().find(|r| r.line == two).or_else(|| releases.iter().find(|r| r.line == one))
}

fn upstream_for(releases: &[PackageRelease], i: &Installation) -> Option<Upstream> {
    let v = i.versions.as_ref()?;
    let r = line_for(releases, &i.version, &v.installed)?;

    // endoflife.date lists the newest line first.
    let newest = releases.first().filter(|n| n.line != r.line).map(|n| n.line.clone());
    let best_node = if v.candidate.is_empty() { &v.installed } else { &v.candidate };
    let ahead = !best_node.is_empty() && {
        let (vendor, node) = (numbers(&r.latest), numbers(best_node));
        !vendor.is_empty() && vendor > node[..node.len().min(vendor.len())].to_vec()
    };

    Some(Upstream {
        line: r.line.clone(),
        latest: r.latest.clone(),
        lts: r.lts,
        eol: r.eol.clone(),
        support_until: r.support_until.clone(),
        newest_line: newest,
        ahead_of_node: ahead,
    })
}

/// The row of one installation; `None` for packages Forge cannot update.
/// `notice` is what somebody decided about its updates.
pub fn row(
    i: &Installation,
    releases: &BTreeMap<String, Vec<PackageRelease>>,
    notice: Option<&UpdateNotice>,
    now: Timestamp,
) -> Option<UpdateRow> {
    let pkg = forge_catalog::find(&i.package)?;
    if !forge_catalog::updatable(pkg) {
        return None;
    }

    let v = i.versions.clone().unwrap_or_else(PackageVersions::unknown);
    let kind = forge_catalog::update_kind(pkg, &v.installed, &v.candidate);
    let upstream = releases.get(pkg.upstream).and_then(|r| upstream_for(r, i));

    let quiet = kind.is_some() && notice.is_some_and(|n| n.is_quiet(&v.candidate, now));

    Some(UpdateRow {
        installation_id: i.id,
        server_id: i.server_id,
        package: i.package.clone(),
        name: pkg.name,
        line: i.version.clone(),
        status: i.status.as_str().to_owned(),
        state: i.state.clone(),
        manager: v.manager,
        os_package: v.package,
        installed: v.installed,
        candidate: v.candidate,
        running: v.running,
        checked_at: (v.checked_at.0 > 0).then_some(v.checked_at),
        kind,
        held: v.held,
        quiet,
        skipped: notice.and_then(|n| n.skipped.clone()),
        snoozed_until: notice.and_then(|n| n.snoozed_until).filter(|t| *t > now),
        previous: notice.and_then(|n| n.previous.clone()).filter(|_| forge_catalog::can_go_back(pkg)),
        needs_migration: kind == Some(UpdateKind::Major) && forge_catalog::major_is_migration(pkg),
        update_policy: i.update_policy.clone(),
        release_notes: pkg.release_notes,
        upstream,
    })
}

/// Whether an installation's builds can be checked: installed, from a
/// package repository.
pub fn checkable(i: &Installation) -> bool {
    i.status == forge_core::model::InstallationStatus::Installed
        && forge_catalog::find(&i.package).is_some_and(forge_catalog::updatable)
}
