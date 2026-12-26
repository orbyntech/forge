//! The package model: categories, kinds and typed parameters.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Runtimes,
    Web,
    Databases,
    Storage,
    Containers,
    Dns,
    Tools,
    Messaging,
    Monitoring,
    DevOps,
}

/// How the package runs once installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// OS packages / files managed by the node's service manager.
    Native,
    /// A container on the node's Docker engine (requires `docker`).
    Container,
    /// Changes the node's role, e.g. joins it to an orchestrator.
    Plugin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamKind {
    /// TCP port, 1–65535.
    Port,
    /// One of a fixed list.
    Choice { options: &'static [&'static str] },
    /// `true` / `false`.
    Bool,
    /// Comma-separated list of lowercase identifiers (`[a-z0-9_-]`).
    List,
    /// A hostname or IP address, or empty.
    Address,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
    pub default: &'static str,
    pub help: &'static str,
    /// Must be `true` to install (licence acceptance).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub must_accept: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Package {
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    pub kind: Kind,
    pub summary: &'static str,
    pub homepage: &'static str,
    pub license: &'static str,
    /// Offered versions; the first one is the default.
    pub versions: &'static [&'static str],
    pub params: &'static [Param],
    /// Packages that must be installed on the same node first.
    pub requires: &'static [&'static str],
    /// Ports the package listens on by default (informational).
    pub ports: &'static [u16],
    /// Supported operating systems (`linux` today).
    pub os: &'static [&'static str],
    /// Free text shown on the card: what the install does and where things go.
    pub notes: &'static str,
    /// Product slug on endoflife.date (vendor release lines, LTS, EOL), or "".
    pub upstream: &'static str,
    /// Container packages: the image repository, whose tags are the versions
    /// (`rustfs/rustfs`). Empty for every other package.
    pub image: &'static str,
    /// The image flavour installed (`ubuntu` of `2022-CU21-ubuntu-22.04`),
    /// or empty for the plain image.
    pub image_variant: &'static str,
    /// Vendor release notes / changelog.
    pub release_notes: &'static str,
    /// Windows: winget package ids to try, `|`-separated; `{line}`, `{major}`
    /// and `{flavor}` are expanded. Empty: not available on Windows.
    pub winget: &'static str,
    /// Windows service the package runs (`{line}` expanded), or empty.
    pub winget_service: &'static str,
    #[serde(skip)]
    pub recipe: &'static str,
}
