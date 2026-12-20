// Node history from the analytics database (D-127).

import { useQuery } from "@tanstack/react-query";

import { ApiError, get } from "./client";

export interface NodePoint {
  /** Start of the minute or hour, epoch ms. */
  t: number;
  cpu_avg: number;
  cpu_max: number;
  mem_used: number;
  mem_total: number;
  disk_used: number;
  disk_total: number;
  rx: number;
  tx: number;
  load1: number;
}

export interface NodeHistory {
  server_id: string;
  from: number;
  to: number;
  resolution: "minute" | "hour";
  points: NodePoint[];
}

export interface Peak {
  t: number;
  value: number;
}

export interface ProcessUsage {
  name: string;
  user: string;
  cpu_avg: number;
  cpu_max: number;
  mem_avg: number;
  mem_max: number;
  minutes: number;
  cmd: string;
}

export interface NodeReport extends NodeHistory {
  cpu_peak: Peak | null;
  mem_peak: Peak | null;
  disk_peak: Peak | null;
  top_cpu: ProcessUsage[];
  top_mem: ProcessUsage[];
}

export const analyticsKeys = {
  all: ["analytics"] as const,
  report: (server: string, hours: number) => ["analytics", "report", server, hours] as const,
};

/** Error codes for analytics that is off, unreachable or not installed. */
const UNAVAILABLE_CODES = ["analytics_off", "analytics_unavailable", "analytics_worker_missing"];

/** Analytics is off, unreachable or its worker binary is missing: an expected state, shown as a note with the server's reason. */
export function analyticsUnavailable(e: unknown): string | undefined {
  if (e instanceof ApiError && UNAVAILABLE_CODES.includes(e.code)) return e.message;
  return undefined;
}

/** The server's `forge-analytics-worker` binary is not installed: an install problem, not a setting. */
export function analyticsWorkerMissing(e: unknown): boolean {
  return e instanceof ApiError && e.code === "analytics_worker_missing";
}

const fin = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const peakOf = (v: unknown): Peak | null => {
  const o = v && typeof v === "object" ? (v as Partial<Peak>) : null;
  return o && typeof o.t === "number" && typeof o.value === "number" ? { t: o.t, value: o.value } : null;
};
const usageOf = (v: unknown): ProcessUsage[] =>
  (Array.isArray(v) ? v : []).flatMap((x: Partial<ProcessUsage> | null) =>
    x && typeof x.name === "string"
      ? [{ name: x.name, user: String(x.user ?? ""), cpu_avg: fin(x.cpu_avg), cpu_max: fin(x.cpu_max), mem_avg: fin(x.mem_avg), mem_max: fin(x.mem_max), minutes: fin(x.minutes), cmd: String(x.cmd ?? "") }]
      : [],
  );

/** Defaults every field of a report, so an older or partial answer still renders. */
function normReport(v: unknown, server: string, from: number, to: number): NodeReport {
  const o = (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  const points = (Array.isArray(o.points) ? o.points : []).flatMap((x: Partial<NodePoint> | null) =>
    x && typeof x.t === "number"
      ? [{ t: x.t, cpu_avg: fin(x.cpu_avg), cpu_max: fin(x.cpu_max), mem_used: fin(x.mem_used), mem_total: fin(x.mem_total), disk_used: fin(x.disk_used), disk_total: fin(x.disk_total), rx: fin(x.rx), tx: fin(x.tx), load1: fin(x.load1) }]
      : [],
  );
  return {
    server_id: typeof o.server_id === "string" ? o.server_id : server,
    from: typeof o.from === "number" ? o.from : from,
    to: typeof o.to === "number" ? o.to : to,
    resolution: o.resolution === "hour" ? "hour" : "minute",
    points,
    cpu_peak: peakOf(o.cpu_peak),
    mem_peak: peakOf(o.mem_peak),
    disk_peak: peakOf(o.disk_peak),
    top_cpu: usageOf(o.top_cpu),
    top_mem: usageOf(o.top_mem),
  };
}

/**
 * A node report for the last `hours` hours: history (minute points up to
 * 48 hours, hourly beyond), peaks and top processes. Refreshes every minute,
 * as new minutes are written once a minute.
 */
export function useNodeReport(server: string, hours: number, enabled = true) {
  return useQuery({
    queryKey: analyticsKeys.report(server, hours),
    enabled,
    refetchInterval: 60_000,
    retry: (n, e) => !analyticsUnavailable(e) && n < 2,
    queryFn: () => {
      const to = Date.now();
      const from = to - hours * 3_600_000;
      return get<unknown>(`/api/v1/servers/${encodeURIComponent(server)}/report?from=${from}&to=${to}`).then((v) => normReport(v, server, from, to));
    },
  });
}
