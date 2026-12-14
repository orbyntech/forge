// Fleet resource history (`GET /api/v1/metrics/history`): average CPU and
// memory of the whole fleet or one cluster, bucketed over a window. An older
// server without the endpoint (404) gives `available: false` and no points;
// any other failure is the query's error, so the page can say so.

import { useQuery } from "@tanstack/react-query";

import { ApiError, get } from "./client";

/** One bucket of the history; a percentage is null when no node reported in it. */
interface MetricsPoint {
  t: number;
  cpu_pct: number | null;
  mem_pct: number | null;
}

/** `GET /metrics/history`, normalized. */
export interface MetricsHistory {
  /** False when the server predates the endpoint. */
  available: boolean;
  points: MetricsPoint[];
}

/** What to fetch: a cluster (or the whole fleet), the window and the bucket width, all in ms. */
interface MetricsWindow {
  cluster?: string | null;
  /** Window length back from now. */
  spanMs: number;
  bucketMs: number;
}

const metricsKeys = {
  history: (w: MetricsWindow) => ["metrics-history", w.cluster ?? "all", w.spanMs, w.bucketMs] as const,
};

const pct = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? Math.max(0, Math.min(100, v)) : null);

/** Fleet (or cluster) CPU and memory averages over the window, refreshed every minute. */
export const useMetricsHistory = (w: MetricsWindow) =>
  useQuery({
    queryKey: metricsKeys.history(w),
    queryFn: async (): Promise<MetricsHistory> => {
      const to = Date.now();
      const p = new URLSearchParams({ from: String(to - w.spanMs), to: String(to), bucket: String(Math.max(1, Math.round(w.bucketMs / 1000))) }); // the server takes seconds
      if (w.cluster) p.set("cluster", w.cluster);
      try {
        const r = await get<{ points?: unknown }>(`/api/v1/metrics/history?${p}`);
        const points = (Array.isArray(r?.points) ? r.points : [])
          .flatMap((x: Partial<MetricsPoint> | null) => (x && typeof x.t === "number" ? [{ t: x.t, cpu_pct: pct(x.cpu_pct), mem_pct: pct(x.mem_pct) }] : []))
          .sort((a, b) => a.t - b.t)
          .slice(-500);
        return { available: true, points };
      } catch (e) {
        if (e instanceof ApiError && e.status === 404) return { available: false, points: [] };
        throw e;
      }
    },
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    refetchInterval: 60_000,
    staleTime: 30_000,
  });
