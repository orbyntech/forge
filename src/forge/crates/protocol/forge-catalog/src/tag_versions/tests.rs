use super::*;

fn list(tags: &[&str], filter: TagFilter<'_>) -> Vec<String> {
    exact_versions(tags.iter().copied(), filter).into_iter().map(|t| t.tag).collect()
}

#[test]
fn versions_sort_by_number_and_moving_tags_are_left_out() {
    let tags = ["latest", "17", "17.9", "17.10", "16.13", "bookworm", "17-alpine", "17.10-alpine3.22", "9.6.24"];
    let plain = TagFilter { variant: Some(""), ..TagFilter::default() };
    assert_eq!(list(&tags, plain), ["17.10", "17.9", "16.13", "9.6.24"]);
    let alpine = TagFilter { variant: Some("alpine"), ..TagFilter::default() };
    assert_eq!(list(&tags, alpine), ["17.10-alpine3.22"]);
}

#[test]
fn pre_releases_and_single_architecture_tags_are_hidden() {
    let tags = [
        "1.1.0",
        "1.1.0-preview.2",
        "v1.0.0-rc.5",
        "v1.0.0-rc.10",
        "1.0.0",
        "1.1.0-arm64",
        "18rc1",
        "18beta2",
        "nightly",
        "1.1.0-dev",
        "main-devenv",
    ];
    assert_eq!(list(&tags, TagFilter::default()), ["1.1.0", "1.0.0"]);
    assert_eq!(
        list(&tags, TagFilter { prereleases: true, variant: Some("") }),
        ["18rc1", "18beta2", "1.1.0", "1.1.0-preview.2", "1.1.0-dev", "1.0.0", "v1.0.0-rc.10", "v1.0.0-rc.5"]
    );
}

#[test]
fn sql_server_updates_are_ordered_by_their_cumulative_update() {
    let tags = [
        "2022-latest",
        "2022-CU9-ubuntu-20.04",
        "2022-CU21-ubuntu-22.04",
        "2022-CU10-GDR2-ubuntu-22.04",
        "2022-CU10-ubuntu-22.04",
        "2022-RTM-ubuntu-20.04",
        "2025-RC1-ubuntu-24.04",
        "2025-CU1-ubuntu-22.04",
        "2025-CU1-ubuntu-24.04",
    ];
    let got = list(&tags, TagFilter { prereleases: false, variant: Some("ubuntu") });
    assert_eq!(
        got,
        [
            "2025-CU1-ubuntu-24.04",
            "2025-CU1-ubuntu-22.04",
            "2022-CU21-ubuntu-22.04",
            "2022-CU10-GDR2-ubuntu-22.04",
            "2022-CU10-ubuntu-22.04",
            "2022-CU9-ubuntu-20.04",
            "2022-RTM-ubuntu-20.04",
        ]
    );
}

#[test]
fn an_update_keeps_the_variant_and_the_line() {
    let tags = ["17.9-alpine3.21", "17.10-alpine3.22", "17.11", "18.1-alpine3.22", "19beta1-alpine3.22"];
    let all = exact_versions(tags, TagFilter { prereleases: true, variant: None });
    let now = TagVersion::parse("17.9-alpine3.21").unwrap();
    let to = |line| newest_after(&now, &all, line).map(|t| t.tag);
    assert_eq!(to(Some("17")).as_deref(), Some("17.10-alpine3.22"));
    assert_eq!(to(None).as_deref(), Some("18.1-alpine3.22"));

    let rebuilt = TagVersion::parse("18.1-alpine3.21").unwrap();
    assert_eq!(newest_after(&rebuilt, &all, None), None, "the same version on a newer base is not an update");
}

#[test]
fn names_without_a_version_are_not_versions() {
    for tag in ["latest", "stable-alpine", "sha-1a2b3c", "RELEASE.2025-09-07T16-13-09Z", "7f3e2d1", "", "v", "-1"] {
        assert_eq!(TagVersion::parse(tag), None, "{tag}");
    }

    assert!(TagVersion::parse("2022-CU21-ubuntu-22.04").unwrap().is_of_line("2022"));
    assert!(!TagVersion::parse("17.10").unwrap().is_of_line("1"));
}
