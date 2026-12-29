//! Whether the services of installed packages run (D-352): Forge names the
//! packages it installed, the agent answers with their state.

/// One package Forge installed on the node.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct WatchedPackage {
    /// The installation's id, echoed in [`PackageState`].
    #[prost(string, tag = "1")]
    pub installation: String,
    /// The catalogue id (`nginx`). The agent looks its service up in its own
    /// catalogue and ignores a package it does not know.
    #[prost(string, tag = "2")]
    pub package: String,
    #[prost(string, tag = "3")]
    pub version: String,
}

/// The packages to report, in every heartbeat answer of a current server.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct WatchedPackages {
    #[prost(message, repeated, tag = "1")]
    pub packages: Vec<WatchedPackage>,
}

/// The state of one package's service.
#[derive(Clone, PartialEq, Eq, Hash, prost::Message)]
pub struct PackageState {
    #[prost(string, tag = "1")]
    pub installation: String,
    /// `running`, `stopped` or `not-installed`, as the recipes say it.
    #[prost(string, tag = "2")]
    pub state: String,
}

/// The state of every watched package that runs a service.
#[derive(Clone, PartialEq, Eq, prost::Message)]
pub struct PackageStates {
    #[prost(message, repeated, tag = "1")]
    pub packages: Vec<PackageState>,
}
