// A cluster's network plan and per-node sync state (`GET /clusters/{id}/fabric`).
// Server: `src/forge/crates/apps/forge-server/src/api/fabric.rs`.
import { useMutation, useQuery } from "@tanstack/react-query";

import type { FabricResponse } from "../components/fabric/FabricForm";
import { get, post } from "./client";

const enc = encodeURIComponent;

/** Query keys of cluster network plans. */
export const fabricKeys = {
  one: (clusterId: string | null | undefined) => ["fabric", clusterId] as const,
};

/**
 * A cluster's network plan (cached; shared by node, cluster, app and stack
 * pages). `follow` polls every 5 s while the reconciler applies the plan.
 */
export const useClusterFabric = (clusterId?: string | null, opts?: { follow?: boolean }) =>
  useQuery({
    queryKey: fabricKeys.one(clusterId),
    queryFn: () => get<FabricResponse>(`/api/v1/clusters/${enc(clusterId ?? "")}/fabric`),
    enabled: !!clusterId,
    staleTime: 30_000,
    refetchInterval: opts?.follow ? (query) => (query.state.data?.status?.applied_by ? 5_000 : false) : false,
  });

/** A free subnet from the pool, its domain, and the subnets other clusters hold. */
export interface FabricSuggestion {
  subnet: string;
  pool: string;
  domain: string;
  taken: { subnet: string; by: string }[];
}

/** Asks the server for the next free subnet of a size (`POST …/fabric/suggest`). */
export const useFabricSuggest = (clusterId?: string) =>
  useMutation({
    mutationFn: (b: { prefix: number; name: string }) => post<FabricSuggestion>(clusterId ? `/api/v1/clusters/${enc(clusterId)}/fabric/suggest` : "/api/v1/fabric/suggest", b),
  });
