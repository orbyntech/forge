//! The analytics settings of `forge.toml` as the values the analytics
//! worker applies (D-136).

use forge_analytics_proto::tuning::Tuning;
use forge_core::analytics::Retention;
use forge_telemetry::analytics_engine::AnalyticsEngine;

use super::AnalyticsSettings;

impl AnalyticsSettings {
    /// Retention from the configuration.
    #[must_use]
    pub fn retention(&self) -> Retention {
        let r = &self.retention;
        Retention {
            node_metrics_days: r.node_metrics_days,
            top_processes_days: r.top_processes_days.unwrap_or(r.node_metrics_days),
            node_rollup_days: r.node_rollup_days,
            app_logs_days: r.app_logs_days,
        }
    }

    /// The `forge.toml` values of the settings changed at runtime.
    #[must_use]
    pub fn tuning(&self) -> Tuning {
        let r = self.retention();

        Tuning {
            node_metrics_days: r.node_metrics_days,
            top_processes_days: r.top_processes_days,
            node_rollup_days: r.node_rollup_days,
            app_logs_days: r.app_logs_days,
            cpu_quota_vcpu: self.cpu_quota_vcpu,
            memory_budget_mb: match self.engine {
                AnalyticsEngine::Duckdb => self.duckdb_memory_mb,
                _ => self.embedded_memory_mb,
            },
            search_max_concurrent: self.search.max_concurrent,
            search_timeout_secs: self.search.timeout_secs,
            search_max_lookback_days: self.search.max_lookback_days,
            search_threads: self.search.threads,
            search_memory_mb: self.search.memory_mb,
            ingest_max_queued_mb: self.ingest.max_queued_mb,
            ingest_max_batch_rows: self.ingest.max_batch_rows,
            ingest_flush_interval_ms: self.ingest.flush_interval_ms,
            min_free_disk_mb: self.min_free_disk_mb,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_documented_values() {
        let t = AnalyticsSettings::default().tuning();
        assert_eq!(
            t.retention(),
            Retention { node_metrics_days: 7, top_processes_days: 7, node_rollup_days: 365, app_logs_days: 30 }
        );
        assert_eq!(t.memory_budget_mb, 256, "duckdb_memory_mb (the default engine)");
        assert!(t.cpu_quota_vcpu.abs() < f64::EPSILON);
        let c = AnalyticsSettings { engine: AnalyticsEngine::Embedded, ..AnalyticsSettings::default() };
        assert_eq!(c.tuning().memory_budget_mb, 1024, "embedded_memory_mb");
    }

    #[test]
    fn top_processes_follow_minute_metrics_unless_set() {
        let mut c = AnalyticsSettings::default();
        c.retention.node_metrics_days = 14;
        assert_eq!(c.tuning().top_processes_days, 14);
        c.retention.top_processes_days = Some(3);
        assert_eq!(c.tuning().top_processes_days, 3);
    }
}
