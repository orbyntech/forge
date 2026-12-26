use std::collections::HashSet;

use forge_catalog::versions::NodeVersions;
use forge_core::model::{AgentStatus, NodeRole, PackageRelease, Server};
use forge_core::package_versions::{ImageTag, ImageTags, ListState, NodeBuilds};
use forge_core::{ServerId, Timestamp, WorkspaceId};

use super::containers::complete;
use super::*;

/// 2026-12-26.
const NOW: Timestamp = Timestamp(1_798_243_200_000);

fn node(name: &str) -> Server {
    Server {
        id: ServerId::new(),
        workspace_id: WorkspaceId::new(),
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: name.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        created_at: NOW,
        drained: false,
    }
}

fn builds(node: &Server, package: &str, channel: &str, list: &[&str], state: ListState) -> NodeBuilds {
    NodeBuilds {
        server_id: node.id,
        package: package.into(),
        channel: channel.into(),
        builds: list.iter().map(|b| (*b).to_owned()).collect(),
        state,
        requested_by: None,
    }
}

fn release(line: &str, latest: &str, lts: bool, eol: &str) -> PackageRelease {
    PackageRelease {
        product: "p".into(),
        line: line.into(),
        latest: latest.into(),
        lts,
        released_at: None,
        latest_at: Some("2026-11-13".into()),
        eol: Some(eol.into()),
        support_until: None,
        fetched_at: NOW,
    }
}

fn all() -> VersionFilter {
    VersionFilter { limit: 100, ..VersionFilter::default() }
}

fn names(l: &VersionList) -> Vec<&str> {
    l.versions.iter().map(|v| v.version.as_str()).collect()
}

#[test]
fn nodes_with_different_systems_share_one_list_newest_first() {
    let pkg = forge_catalog::find("postgresql").unwrap();
    let (a, b) = (node("lab-a"), node("lab-b"));
    let old = ListState::good(Timestamp(NOW.0 - 3 * 3_600_000));
    let lists = [
        builds(&a, "postgresql", "17", &["17.10-1.pgdg24.04+1", "17.9-1.pgdg24.04+1"], old.clone()),
        builds(&a, "postgresql", "18", &["18.4-1.pgdg24.04+1", "18~rc1-1.pgdg24.04+1"], old.clone()),
        builds(&b, "postgresql", "17", &["17.10-1PGDG.rhel9", "$(reboot)"], ListState::good(NOW)),
        builds(&b, "postgresql", "15", &["15.20-1PGDG.rhel9"], ListState::good(NOW)),
    ];
    let releases = [
        release("18", "18.4", false, "2030-11-14"),
        release("17", "17.10", false, "2029-11-08"),
        release("15", "15.20", false, "2026-11-11"),
    ];
    let nodes = [a.clone(), b.clone()];
    let s = Sources { nodes: &nodes, able: &HashSet::new(), builds: &lists, tags: None, releases: &releases, now: NOW };

    let l = build_list(pkg, &s, &all());
    assert_eq!(names(&l), ["18.4", "17.10", "17.9", "15.20"], "by number, no previews");
    assert_eq!(l.versions[1].nodes, [a.id, b.id]);
    assert_eq!(l.versions[2].nodes, [a.id], "lab-b does not offer it");
    assert_eq!(l.versions[1].released_at.as_deref(), Some("2026-11-13"));
    assert!(l.versions[0].latest && l.versions[0].recommended);
    assert!(l.versions[3].end_of_life && !l.versions[1].end_of_life);
    assert_eq!(l.checked_at, old.checked_at, "the oldest read counts");
    assert!(!l.stale);

    let narrow = build_list(pkg, &s, &VersionFilter { search: "17.".into(), ..all() });
    assert_eq!(names(&narrow), ["17.10", "17.9"]);
    let previews = build_list(pkg, &s, &VersionFilter { prereleases: true, search: "18".into(), ..all() });
    assert_eq!(names(&previews), ["18.4", "18~rc1"]);
    let page = build_list(pkg, &s, &VersionFilter { offset: 1, limit: 2, ..VersionFilter::default() });
    assert_eq!((names(&page), page.total), (vec!["17.10", "17.9"], 4));
}

#[test]
fn long_term_support_is_recommended_where_the_vendor_marks_it() {
    let pkg = forge_catalog::find("nodejs").unwrap();
    let a = node("lab-a");
    let lists = [
        builds(&a, "nodejs", "24", &["24.3.0-1nodesource1"], ListState::good(NOW)),
        builds(&a, "nodejs", "22", &["22.24.0-1nodesource1"], ListState::good(NOW)),
    ];
    let releases = [release("24", "24.3.0", false, "2028-04-30"), release("22", "22.24.0", true, "2027-04-30")];
    let s = Sources { nodes: &[a], able: &HashSet::new(), builds: &lists, tags: None, releases: &releases, now: NOW };
    let l = build_list(pkg, &s, &all());
    assert!(l.versions[0].latest && !l.versions[0].recommended);
    assert!(l.versions[1].lts && l.versions[1].recommended);
}

#[test]
fn a_failed_read_keeps_the_list_and_says_it_is_old() {
    let pkg = forge_catalog::find("docker").unwrap();
    let a = node("lab-a");
    let state = ListState::good(Timestamp(NOW.0 - 3_600_000)).failed(NOW, "no route to host".into());
    let lists = [builds(&a, "docker", "stable", &["5:29.10.2-1~ubuntu.24.04~noble"], state)];
    let s = Sources { nodes: &[a], able: &HashSet::new(), builds: &lists, tags: None, releases: &[], now: NOW };
    let l = build_list(pkg, &s, &all());
    assert_eq!(names(&l), ["29.10.2"]);
    assert!(l.stale && l.error.as_deref() == Some("no route to host"));

    // Never read at all: the channels built into Forge still install.
    let none = build_list(
        pkg,
        &Sources { nodes: &[], able: &HashSet::new(), builds: &[], tags: None, releases: &[], now: NOW },
        &all(),
    );
    assert!(none.versions.is_empty() && none.checked_at.is_none() && !none.stale);
    assert_eq!(none.channels, ["stable"]);
}

fn tag(name: &str, digest: Option<&str>) -> ImageTag {
    ImageTag { name: name.into(), digest: digest.map(str::to_owned), published_at: Some("2026-12-18".into()) }
}

fn sql_tags() -> Vec<ImageTag> {
    vec![
        tag("2022-latest", Some("sha256:22")),
        tag("2022-CU21-ubuntu-22.04", Some("sha256:22")),
        tag("2022-CU20-ubuntu-22.04", None),
        tag("2025-CU1-ubuntu-24.04", None),
        tag("2022-CU21-rhel-9.1", None),
        tag("2025-RC1-ubuntu-24.04", None),
    ]
}

#[test]
fn image_versions_come_from_its_tags() {
    let pkg = forge_catalog::find("sqlserver").unwrap();
    let tags = ImageTags { image: pkg.image.into(), tags: sql_tags(), state: ListState::good(NOW) };
    let s = Sources { nodes: &[], able: &HashSet::new(), builds: &[], tags: Some(&tags), releases: &[], now: NOW };
    let l = build_list(pkg, &s, &all());
    assert_eq!(names(&l), ["2025-CU1-ubuntu-24.04", "2022-CU21-ubuntu-22.04", "2022-CU20-ubuntu-22.04"]);
    assert_eq!((l.versions[1].channel, l.versions[1].line.as_str()), ("2022", "2022"));
    assert_eq!(l.versions[0].released_at.as_deref(), Some("2026-12-18"));
}

#[test]
fn a_moving_tag_is_told_by_its_digest_or_label() {
    let sql = forge_catalog::find("sqlserver").unwrap();
    let runs = |tag: &str, digest: &str, label: &str| NodeVersions {
        manager: "docker".into(),
        installed: tag.into(),
        digest: digest.into(),
        running: label.into(),
        ..NodeVersions::default()
    };

    let v = complete(sql, "2022", runs("2022-latest", "sha256:22", "16.0.4215.2"), &sql_tags());
    assert_eq!((v.installed.as_str(), v.candidate.as_str()), ("2022-CU21-ubuntu-22.04", "2022-CU21-ubuntu-22.04"));

    let v = complete(sql, "2022", runs("2022-CU20-ubuntu-22.04", "", ""), &sql_tags());
    assert_eq!(v.candidate, "2022-CU21-ubuntu-22.04", "an update stays on its line");

    let rustfs = forge_catalog::find("rustfs").unwrap();
    let tags = [tag("latest", None), tag("1.1.0", None), tag("1.0.0", None), tag("1.2.0-preview.1", None)];
    let v = complete(rustfs, "latest", runs("latest", "", "1.0.0"), &tags);
    assert_eq!((v.installed.as_str(), v.candidate.as_str()), ("1.0.0", "1.1.0"));

    let v = complete(rustfs, "latest", runs("latest", "sha256:other", ""), &tags);
    assert_eq!((v.installed.as_str(), v.candidate.as_str()), ("latest", ""), "unknown stays unknown");
}

#[test]
fn a_request_names_a_channel_or_a_version_in_the_strict_format() {
    let pg = forge_catalog::find("postgresql").unwrap();
    assert_eq!(Choice::parse(pg, "17").unwrap(), Choice::Channel("17"));
    assert_eq!(Choice::parse(pg, "17.7").unwrap(), Choice::Exact("17.7".into()));

    for bad in ["17.7; id", "$(id)", "17.7 ", "", "9.6.1", "latest", "../17"] {
        assert!(Choice::parse(pg, bad).is_err(), "{bad}");
    }
}
