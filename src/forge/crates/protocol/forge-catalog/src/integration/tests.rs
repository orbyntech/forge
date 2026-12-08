//! Tests of the integration notes.
#![allow(clippy::panic, reason = "tests fail with panic!")]

use super::*;

#[test]
fn every_catalog_package_is_explained() {
    for p in crate::CATALOG {
        let i = integration(p.id).unwrap_or_else(|| panic!("no integration notes for {}", p.id));
        assert!(!i.role.is_empty() && !i.usage.is_empty(), "{}", p.id);
    }
}
