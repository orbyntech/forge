//! The engine that stores analytics, as `forge.toml` and the API name it.

use serde::Deserialize;

/// Which engine stores analytics (node history, logs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnalyticsEngine {
    /// No analytics: live views only.
    Off,
    /// The ClickHouse engine run by Forge itself on `127.0.0.1` (a separate,
    /// supervised process; the engine is a separate download). `chdb` is
    /// accepted as an alias.
    #[serde(alias = "chdb")]
    Embedded,
    /// A ClickHouse server, local or remote.
    Clickhouse,
    /// DuckDB inside the analytics worker (D-143): no separate engine
    /// process, one database file per day under `<data_dir>/analytics/duckdb`.
    /// The default (D-144): small and medium installs.
    #[default]
    Duckdb,
    /// A PostgreSQL database (small installs).
    Postgres,
    /// Rows kept in the analytics worker's memory only, for tests and
    /// trials: nothing survives a restart.
    Memory,
}
