//! Recipe scripts: the shared prelude, the Windows runner, lifecycle actions and the full script.

use crate::tag_versions::{self, TagVersion};
use crate::versions::{self, UpdateKind};
use crate::{Category, Package};

/// Shared shell functions available to every recipe.
pub const PRELUDE: &str = include_str!("../recipes/_prelude.sh");

/// The Windows recipe runner (PowerShell, winget), driven by the package's
/// `winget` ids and the validated variables.
pub const WINGET_RUNNER: &str = include_str!("../recipes/_winget.ps1");

/// Lifecycle actions a recipe implements.
pub const ACTIONS: &[&str] =
    &["install", "uninstall", "start", "stop", "restart", "status", "versions", "upgrade", ROLLBACK, AVAILABLE];

/// Actions that only read state on the node.
pub const READ_ONLY_ACTIONS: &[&str] = &["status", "versions", AVAILABLE];

/// Lists the builds a node could install, for every channel at once. The
/// vendor's repository is read from a scratch folder: the node is not
/// changed.
pub const AVAILABLE: &str = "available";

/// Puts back the build that ran before an update; only for packages whose
/// data an older version can read ([`can_go_back`]).
pub const ROLLBACK: &str = "rollback";

/// Reserved parameter: the exact OS package build to install or upgrade to.
pub const BUILD_PARAM: &str = "build";

/// Whether Forge can report and apply updates (`versions`, `upgrade`): the
/// package comes from a repository, a container registry or a release page.
#[must_use]
pub fn updatable(pkg: &Package) -> bool {
    pkg.recipe.contains("OS_PKG=")
        || pkg.recipe.contains("pkg_versions()")
        || !pkg.winget.is_empty()
        || !pkg.image.is_empty()
}

/// Whether an older version may replace a newer one: only where the package
/// keeps no data of its own that the newer version may have converted.
#[must_use]
pub fn can_go_back(pkg: &Package) -> bool {
    matches!(pkg.category, Category::Runtimes | Category::Web | Category::Tools)
}

/// Whether a new major version needs its data converted: a migration that
/// someone plans, never one click.
#[must_use]
pub fn major_is_migration(pkg: &Package) -> bool {
    matches!(pkg.category, Category::Databases | Category::Storage | Category::Messaging | Category::DevOps)
}

/// The full script the helper runs for `action`: prelude + recipe.
#[must_use]
pub fn script(pkg: &Package, action: &str) -> String {
    if action == AVAILABLE {
        return available_script(pkg);
    }

    format!("{PRELUDE}\n# ---- recipe: {} ----\n{}\nforge_dispatch \"$@\"\n", pkg.id, pkg.recipe)
}

/// Lists the builds of every channel: each runs the recipe's own settings in
/// a subshell and calls `pkg_available`. Prints one JSON line.
fn available_script(pkg: &Package) -> String {
    use std::fmt::Write as _;

    let mut out = format!(
        "{PRELUDE}\nPROBE=\"$(mktemp -d)\"\ntrap 'rm -rf \"$PROBE\"' EXIT\nneed_supported\nos_refresh\n_json=\"\"\n"
    );

    // Channels come from the compiled-in catalog, never from a request.
    // Writing to a String cannot fail.
    for (n, channel) in pkg.versions.iter().enumerate() {
        let _ = write!(
            out,
            "forge_channel_{n}() (\nset +e\nFORGE_PKG_VERSION='{channel}'\nVERSION='{channel}'\n{}\npkg_available\n)\n\
             _json=\"$_json${{_json:+,}}\\\"{channel}\\\":$(forge_channel_{n} | awk 'NF && !seen[$0]++' | sort_builds | json_list)\"\n",
            pkg.recipe
        );
    }

    out.push_str("printf '{\"manager\":\"%s\",\"channels\":{%s}}\\n' \"$(pkg_mgr)\" \"$_json\"\n");

    out
}

/// How big the update of `pkg` from `from` to `to` is; `None` when `to` is
/// not newer or either is unknown.
#[must_use]
pub fn update_kind(pkg: &Package, from: &str, to: &str) -> Option<UpdateKind> {
    if from.is_empty() || to.is_empty() {
        return None;
    }

    if pkg.image.is_empty() {
        return versions::classify(from, to);
    }

    tag_versions::classify(&TagVersion::parse(from)?, &TagVersion::parse(to)?)
}
