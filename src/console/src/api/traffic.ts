// Route throughput through the edges (`GET /api/v1/traffic`). `useTraffic`
// is the model for a hook that never throws: it catches the request and
// defaults every field, so an older server or a failed call shows no traffic.

import { useQuery } from "@tanstack/react-query";

import { get } from "./client";

export interface Flow {
  requests: number;
  in_bps: number;
  out_bps: number;
}
export interface NodeFlow {
  requests: number;
  /** Edges → this node (requests), bytes/s. */
  to_bps: number;
  /** This node → edges (responses), bytes/s. */
  from_bps: number;
}
export interface TrafficReport {
  window_secs: number;
  total: Flow;
  edges: Record<string, Flow & { sites: Record<string, Flow> }>;
  nodes: Record<string, NodeFlow>;
  unmatched: Record<string, NodeFlow>;
  /** Edges that could not read their traffic, with the reason. */
  unread: Record<string, string>;
}

/** Query keys of edge traffic. */
const trafficKeys = {
  cluster: (clusterId: string | null | undefined) => ["traffic", clusterId ?? "all"] as const,
};

/** Route throughput through the edges (last minute), refreshed every 15 s. */
export const useTraffic = (clusterId?: string | null) =>
  useQuery({
    queryKey: trafficKeys.cluster(clusterId),
    // Always a complete report: an older control plane (no /traffic yet) or a
    // failed request shows "no traffic" instead of breaking the page.
    queryFn: async (): Promise<TrafficReport> => {
      const r = await get<Partial<TrafficReport>>(`/api/v1/traffic${clusterId ? `?cluster_id=${encodeURIComponent(clusterId)}` : ""}`).catch(() => ({}) as Partial<TrafficReport>);
      const ok = r && typeof r === "object";
      return {
        window_secs: (ok && r.window_secs) || 60,
        total: { requests: 0, in_bps: 0, out_bps: 0, ...(ok ? r.total : undefined) },
        edges: (ok && r.edges) || {},
        nodes: (ok && r.nodes) || {},
        unmatched: (ok && r.unmatched) || {},
        unread: (ok && r.unread) || {},
      };
    },
    refetchInterval: 15_000,
    staleTime: 10_000,
  });
