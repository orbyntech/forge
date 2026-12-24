import type { AnalyticsStorage } from "../../api/analyticsQueries";

interface Example {
  name: string;
  sql: string;
}

const DUCKDB: Example[] = [
  { name: "Newest log lines", sql: "SELECT epoch_ms(ts) AS time, level, container_name, message\nFROM app_logs\nORDER BY ts DESC\nLIMIT 100" },
  { name: "Log lines per day", sql: "SELECT CAST(epoch_ms(ingest_ts) AS DATE) AS day, count(*) AS lines, sum(length(message)) AS characters\nFROM app_logs\nGROUP BY day\nORDER BY day DESC" },
  { name: "Containers that log the most", sql: "SELECT container_name, count(*) AS lines, sum(length(message)) AS characters\nFROM app_logs\nGROUP BY container_name\nORDER BY characters DESC" },
  { name: "Delete debug lines older than 7 days", sql: "DELETE FROM app_logs\nWHERE level IN ('Debug', 'Verbose')\n  AND ts < epoch_ms(now()) - 7 * 86400000" },
  { name: "Delete the logs of one container", sql: "DELETE FROM app_logs\nWHERE container_name = '<container-name>'" },
];

const CLICKHOUSE: Example[] = [
  { name: "Newest log lines", sql: "SELECT ts, level, container_name, message\nFROM app_logs\nORDER BY ts DESC\nLIMIT 100" },
  { name: "Log lines per day", sql: "SELECT toDate(ingest_ts) AS day, count() AS lines, sum(length(message)) AS characters\nFROM app_logs\nGROUP BY day\nORDER BY day DESC" },
  { name: "Containers that log the most", sql: "SELECT container_name, count() AS lines, sum(length(message)) AS characters\nFROM app_logs\nGROUP BY container_name\nORDER BY characters DESC" },
  { name: "Delete debug lines older than 7 days", sql: "DELETE FROM app_logs\nWHERE level IN ('Debug', 'Verbose')\n  AND ts < now() - INTERVAL 7 DAY" },
  { name: "Delete the logs of one container", sql: "DELETE FROM app_logs\nWHERE container_name = '<container-name>'" },
];

/** Starting points in the store's own SQL dialect. */
export const examplesFor = (dialect: AnalyticsStorage["dialect"]): Example[] => (dialect === "duckdb" ? DUCKDB : CLICKHOUSE);
