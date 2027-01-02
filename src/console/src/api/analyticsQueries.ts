// The analytics store for administrators (D-297): what it holds, SQL on it
// and saved queries. Needs `analytics.query` (Admin and Platform admin);
// running a statement may ask for a step-up.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { analyticsSettingsKeys } from "./analyticsSettings";
import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import { logKeys } from "./logs";

interface SqlColumn {
  name: string;
  /** The engine's type name. */
  kind: string;
}

export interface StorageTable {
  name: string;
  rows: number;
  /** null: the engine keeps several tables in one file (DuckDB). */
  bytes: number | null;
  /** Event time of the oldest and newest row, epoch ms. */
  oldest: number | null;
  newest: number | null;
  columns: SqlColumn[];
}

export type StorageKind = "logs" | "metrics" | "processes" | "rollups";

interface StorageGroup {
  kind: StorageKind;
  bytes: number;
  files: number;
  tables: StorageTable[];
}

export interface AnalyticsStorage {
  /** Which SQL dialect the store speaks. */
  dialect: "duckdb" | "clickhouse";
  groups: StorageGroup[];
}

/** The stored log events of one service. */
export interface ServiceLogs {
  /** null: events of no service (syslog, other containers' output). */
  service_id: string | null;
  rows: number;
  /** Bytes of their text before compression. */
  text_bytes: number;
  oldest: number | null;
  newest: number | null;
}

export type SqlOutcome =
  | { kind: "rows"; columns: SqlColumn[]; rows: (string | null)[][]; truncated: boolean }
  /** A DELETE that was only counted. */
  | { kind: "would_delete"; table: string; rows: number }
  | { kind: "deleted"; table: string; rows: number };

export interface SavedQuery {
  id: string;
  name: string;
  sql: string;
}

const queryKeys = {
  storage: () => [...analyticsSettingsKeys.all, "storage"] as const,
  logServices: () => [...queryKeys.storage(), "services"] as const,
  saved: () => [...analyticsSettingsKeys.all, "saved-queries"] as const,
};

const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const text = (v: unknown): string => (typeof v === "string" ? v : "");
const obj = (v: unknown): Record<string, unknown> => (v && typeof v === "object" ? (v as Record<string, unknown>) : {});
const list = (v: unknown): Record<string, unknown>[] => (Array.isArray(v) ? v.map(obj) : []);
const columns = (v: unknown): SqlColumn[] => list(v).map((c) => ({ name: text(c.name), kind: text(c.kind) }));

const KINDS: StorageKind[] = ["logs", "metrics", "processes", "rollups"];

/** Defaults every field; a group this console does not know is left out. */
export function toStorage(x: unknown): AnalyticsStorage {
  const o = obj(x);
  return {
    dialect: o.engine === "duckdb" ? "duckdb" : "clickhouse",
    groups: list(o.groups).flatMap((g): StorageGroup[] => {
      const kind = KINDS.find((k) => k === g.kind);
      if (!kind) return [];
      const tables = list(g.tables).map((t) => ({
        name: text(t.name),
        rows: num(t.rows) ?? 0,
        bytes: num(t.bytes),
        oldest: num(t.oldest),
        newest: num(t.newest),
        columns: columns(t.columns),
      }));
      return [{ kind, bytes: num(g.bytes) ?? 0, files: num(g.files) ?? 0, tables }];
    }),
  };
}

export const toServiceLogs = (x: unknown): ServiceLogs[] =>
  list(obj(x).items).map((s) => ({
    service_id: typeof s.service_id === "string" && s.service_id ? s.service_id : null,
    rows: num(s.rows) ?? 0,
    text_bytes: num(s.text_bytes) ?? 0,
    oldest: num(s.oldest),
    newest: num(s.newest),
  }));

export function toOutcome(x: unknown): SqlOutcome {
  const o = obj(x);
  if (o.kind === "would_delete" || o.kind === "deleted") return { kind: o.kind, table: text(o.table), rows: num(o.rows) ?? 0 };
  const rows = Array.isArray(o.rows) ? o.rows.map((r) => (Array.isArray(r) ? r.map((v) => (typeof v === "string" ? v : null)) : [])) : [];
  return { kind: "rows", columns: columns(o.columns), rows, truncated: o.truncated === true };
}

/** Sizes and row counts. Reading them opens every file, so it is not polled. */
export const useAnalyticsStorage = () =>
  useQuery({
    queryKey: queryKeys.storage(),
    queryFn: async () => toStorage(await get<unknown>("/api/v1/analytics/storage")),
    retry: (n, e) => !(e instanceof ApiError) && n < 2,
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  });

/** Log events per service, the largest first. Reads every event, so it is not polled either. */
export const useLogServices = () =>
  useQuery({
    queryKey: queryKeys.logServices(),
    queryFn: async () => toServiceLogs(await get<unknown>("/api/v1/analytics/storage/services")),
    retry: (n, e) => !(e instanceof ApiError) && n < 2,
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  });

/** Reads the storage figures and the sizes per service again. */
export function useRefreshStorage() {
  const qc = useQueryClient();
  return () => void qc.invalidateQueries({ queryKey: queryKeys.storage() });
}

/** Whose logs to delete: one service, a removed service, the events of no service, or all. */
export type LogTarget = { kind: "service"; id: string } | { kind: "removed"; id: string } | { kind: "none" } | { kind: "all" };

/** The `DELETE` for events that no longer have a service to purge. */
export function clearSql(t: { kind: "removed"; id: string } | { kind: "none" }, before: number | undefined, dialect: AnalyticsStorage["dialect"]): string {
  const whose = t.kind === "none" ? "service_id IS NULL" : `service_id = '${t.id.replace(/[^0-9a-f-]/gi, "")}'`;
  if (before === undefined) return `DELETE FROM app_logs WHERE ${whose}`;
  return `DELETE FROM app_logs WHERE ${whose} AND ts < ${dialect === "duckdb" ? before : `fromUnixTimestamp64Milli(${before})`}`;
}

/** Deletes stored log events, optionally only those before a time (epoch ms). Resolves to how many. */
export const useClearLogs = (dialect: AnalyticsStorage["dialect"]) =>
  useAction(
    async ({ target, before }: { target: LogTarget; before?: number }): Promise<number> => {
      if (target.kind === "removed" || target.kind === "none") {
        const o = toOutcome(await post<unknown>("/api/v1/analytics/query", { sql: clearSql(target, before, dialect), confirm: true }));
        return o.kind === "deleted" ? o.rows : 0;
      }
      const body = target.kind === "all" ? { all: true, before } : { service_id: target.id, before };
      return num(obj(await post<unknown>("/api/v1/logs/purge", body)).deleted) ?? 0;
    },
    [queryKeys.storage(), logKeys.all],
  );

/** File formats of a log export. */
export type LogExportFormat = "txt" | "tsv" | "parquet";

/** Same-origin link that downloads the stored logs of `t` as `<name>.<format>`. */
export function logExportHref(t: LogTarget, format: LogExportFormat, name: string): string {
  const p = new URLSearchParams({ format, name });
  if (t.kind === "none") p.set("service", "none");
  else if (t.kind !== "all") p.set("service", t.id);
  return `/api/v1/analytics/logs/export?${p}`;
}

/** Starts the browser's download of an export. The check before it is where a step-up is asked for: a download cannot. */
export const useExportLogs = () =>
  useMutation({
    mutationFn: async ({ target, format, name }: { target: LogTarget; format: LogExportFormat; name: string }) => {
      const href = logExportHref(target, format, name);
      await get<void>(`${href}&check=true`);
      const a = document.createElement("a");
      a.href = href;
      a.download = "";
      document.body.append(a);
      a.click();
      a.remove();
    },
  });

/** Runs one statement. Without `confirm` a DELETE only counts its rows. */
export const useRunSql = () =>
  useMutation({
    mutationFn: async (b: { sql: string; confirm?: boolean }) => {
      const started = performance.now();
      const outcome = toOutcome(await post<unknown>("/api/v1/analytics/query", b));
      return { outcome, ms: performance.now() - started };
    },
  });

/** Every saved query by name; administrators share one list. */
export const useSavedQueries = () =>
  useQuery({
    queryKey: queryKeys.saved(),
    queryFn: async () => list(obj(await get<unknown>("/api/v1/analytics/queries")).items).map((q): SavedQuery => ({ id: text(q.id), name: text(q.name), sql: text(q.sql) })),
    staleTime: 30_000,
  });

/** Saves a new query, or replaces the one with `id`. */
export const useSaveQuery = () =>
  useAction(
    ({ id, name, sql }: { id?: string; name: string; sql: string }) =>
      id ? api<SavedQuery>("PUT", `/api/v1/analytics/queries/${encodeURIComponent(id)}`, { name, sql }) : post<SavedQuery>("/api/v1/analytics/queries", { name, sql }),
    [queryKeys.saved()],
  );

export const useDeleteQuery = () => useAction((id: string) => api<void>("DELETE", `/api/v1/analytics/queries/${encodeURIComponent(id)}`), [queryKeys.saved()]);
