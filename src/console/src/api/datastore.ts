// The main data store (D-358): what the database behind Forge holds, and
// clearing finished history from it. Platform administrators only; changes
// need an MFA-verified session.
import { useQueries, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, get, post } from "./client";
import { useAction } from "./hooks";

/** History that can be cleared. */
export type StoreHistory = "jobs" | "deployments" | "alarms" | "notifications" | "activity" | "health_history";

/** What a group of tables is for. */
export type StoreArea = StoreHistory | "configuration" | "command_log" | "audit_log";

interface StoreTable {
  name: string;
  rows: number;
  /** Its indexes included. */
  bytes: number;
}

export interface StoreAreaView {
  area: StoreArea;
  rows: number;
  bytes: number;
  /** Forge deletes entries of this age by itself; null: it keeps them. */
  keep_days: number | null;
  /** The smallest age that may be cleared; null: nothing here may be. */
  clear_min_days: number | null;
  /** The largest first. */
  tables: StoreTable[];
}

export interface DataStoreView {
  engine: "sqlite" | "postgres";
  version: string;
  size_bytes: number;
  /** Room inside the file that new data fills first; SQLite only. */
  free_bytes: number | null;
  /** The write-ahead log next to the file; SQLite only. */
  wal_bytes: number | null;
  /** The row counts are the engine's estimates. */
  rows_estimated: boolean;
  /** The file can be compacted while Forge runs. */
  can_compact: boolean;
  read_at: number;
  /** The largest first. */
  areas: StoreAreaView[];
}

interface Cleared {
  removed: number;
  /** Some are left: one request deletes a limited number. */
  more: boolean;
}

interface Compacted {
  before_bytes: number;
  after_bytes: number;
}

const BASE = "/api/v1/server/datastore";
const KEY = ["datastore"] as const;

/** Reading walks the whole file, so it is not polled. */
export const useDataStore = () =>
  useQuery({
    queryKey: [...KEY, "view"],
    queryFn: () => get<DataStoreView>(BASE),
    retry: (n, e) => !(e instanceof ApiError) && n < 2,
    staleTime: 60_000,
    refetchOnWindowFocus: false,
  });

/** Reads the figures again. */
export function useRefreshDataStore() {
  const qc = useQueryClient();
  return () => void qc.invalidateQueries({ queryKey: KEY });
}

/** How many entries clearing would delete, for each of `kinds`. */
export const useHistoryCounts = (kinds: StoreHistory[], days: number) =>
  useQueries({
    queries: kinds.map((what) => ({
      queryKey: [...KEY, "count", what, days],
      queryFn: () => get<{ entries: number }>(`${BASE}/history?what=${what}&older_than_days=${days}`),
      retry: false,
      staleTime: 30_000,
      refetchOnWindowFocus: false,
    })),
  });

export const useClearHistory = () =>
  useAction(({ what, days }: { what: StoreHistory; days: number }) => post<Cleared>(`${BASE}/clear`, { what, older_than_days: days }), [[...KEY]]);

/** Gives the free room inside a SQLite file back to the disk. */
export const useCompactDataStore = () => useAction(() => post<Compacted>(`${BASE}/compact`, {}), [[...KEY]]);
