//! Tests for read-ahead, path normalisation and root names.

use forge_core::files::RootKind;

use super::paths::{normalize, root_name};
use super::session::slice_ahead;

#[test]
fn read_ahead_serves_what_it_covers() {
    let buf: Vec<u8> = (0..=255u8).cycle().take(1000).collect();
    assert_eq!(slice_ahead(100, &buf, 100, 10).as_deref(), Some(&buf[0..10]));
    assert_eq!(slice_ahead(100, &buf, 600, 32).as_deref(), Some(&buf[500..532]));

    // A short tail: the client asks again for the rest.
    assert_eq!(slice_ahead(100, &buf, 1090, 32).as_deref(), Some(&buf[990..1000]));
    assert_eq!(slice_ahead(100, &buf, 1100, 32), None, "past the buffer");
    assert_eq!(slice_ahead(100, &buf, 99, 32), None, "before the buffer");
}

#[test]
fn client_paths_cannot_climb_out() {
    assert_eq!(normalize("/a/../../etc/passwd"), "/etc/passwd");
    assert_eq!(normalize("."), "/");
    assert_eq!(normalize("web//conf/./x"), "/web/conf/x");
    assert_eq!(normalize("/.."), "/");
}

#[test]
fn root_names_are_safe_and_unique() {
    assert_eq!(root_name("Web App!", "fr_aaaa11", RootKind::Service, &[]), "Web-App");
    assert_eq!(root_name("x", "node", RootKind::Node, &[]), "node");
    assert_eq!(root_name("Web App", "fr_bbbb22", RootKind::Service, &["Web-App".into()]), "Web-App-bbbb22");
    assert_eq!(root_name("../..", "fr_cccc33", RootKind::Service, &[]), "fr_cccc33");
}
