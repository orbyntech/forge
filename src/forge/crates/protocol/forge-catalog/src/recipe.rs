//! Recipe scripts: the shared prelude, the Windows runner, lifecycle actions and the full script.

use crate::Package;

/// Shared shell functions available to every recipe.
pub const PRELUDE: &str = include_str!("../recipes/_prelude.sh");

/// The Windows recipe runner (PowerShell, winget), driven by the package's
/// `winget` ids and the validated variables.
pub const WINGET_RUNNER: &str = include_str!("../recipes/_winget.ps1");

/// Lifecycle actions a recipe implements.
pub const ACTIONS: &[&str] = &["install", "uninstall", "start", "stop", "restart", "status", "versions", "upgrade"];

/// Actions that only read state on the node.
pub const READ_ONLY_ACTIONS: &[&str] = &["status", "versions"];

/// Reserved parameter: the exact OS package build to install or upgrade to.
pub const BUILD_PARAM: &str = "build";

/// Whether the recipe installs from a package repository, so Forge can
/// report and apply updates (`versions` / `upgrade`).
#[must_use]
pub fn updatable(pkg: &Package) -> bool {
    pkg.recipe.contains("OS_PKG=") || !pkg.winget.is_empty()
}

/// The full script the helper runs: prelude + recipe.
#[must_use]
pub fn script(pkg: &Package) -> String {
    format!("{PRELUDE}\n# ---- recipe: {} ----\n{}\nforge_dispatch \"$@\"\n", pkg.id, pkg.recipe)
}
