// The Project › Environment › Service tree every workload page reads, joined
// in the browser from the list queries (no per-row requests), with per-node
// health from one summary request.
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";

import { buildTree, type CheckStatus, type HealthMap, type TreeEnv, type TreeProject, type TreeService } from "../lib/explorerTree";
import { get } from "./client";
import { useAllEnvironments, useClusters, useProjects, useServices, useServers } from "./hooks";
import type { Cluster, Environment, HealthSummaryList, Project, Server } from "./types";

const explorerKeys = { all: ["explorer"] as const, healthSummary: () => [...explorerKeys.all, "health-summary"] as const };

/** Normalizes the summary; `items: []` when the server is older or the request fails. */
function normSummary(r: unknown): HealthSummaryList {
  const o = (r && typeof r === "object" ? r : {}) as Partial<HealthSummaryList>;
  const items = Array.isArray(o.items) ? o.items : [];
  return {
    truncated: o.truncated === true,
    items: items
      .filter((x) => x && typeof x.service_id === "string")
      .map((x) => ({ service_id: x.service_id, instances: Array.isArray(x.instances) ? x.instances.filter((i) => i && typeof i.server_id === "string") : [] })),
  };
}

/** Per-node health of every visible service in one request; refreshed every 15 s like the health tab. */
const useHealthSummary = () =>
  useQuery({
    queryKey: explorerKeys.healthSummary(),
    queryFn: () => get<unknown>(`/api/v1/services/health-summary`).then(normSummary),
    refetchInterval: 15_000,
    staleTime: 10_000,
  });

function toHealthMap(list: HealthSummaryList | undefined): HealthMap {
  const m = new Map<string, Map<string, CheckStatus>>();
  for (const a of list?.items ?? []) m.set(a.service_id, new Map(a.instances.map((i) => [i.server_id, i.status])));
  return m;
}

/** One service with where it sits: the row type of every workload table. */
export interface WorkloadRow {
  s: TreeService;
  env: TreeEnv;
  project: TreeProject;
  cluster: Cluster | undefined;
}

/** Everything the workload pages need, joined once. Lists default to `[]`; `error` is the first failed list. */
export interface Workloads {
  tree: TreeProject[];
  rows: WorkloadRow[];
  projects: Project[];
  environments: Environment[];
  clusters: Cluster[];
  servers: Server[];
  clusterOf: (id: string | null | undefined) => Cluster | undefined;
  isLoading: boolean;
  error: unknown;
}

/** The workload tree plus flat service rows, projects, environments, clusters and nodes. */
export function useWorkloads(): Workloads {
  const projects = useProjects();
  const environments = useAllEnvironments();
  const services = useServices();
  const servers = useServers();
  const health = useHealthSummary();
  const clusters = useClusters();
  return useMemo(() => {
    const cl = Array.isArray(clusters.data) ? clusters.data : [];
    const byId = new Map(cl.map((c) => [c.id, c]));
    const swarm = new Set(cl.filter((c) => c.mode === "swarm").map((c) => c.id));
    const tree = buildTree(projects.data ?? [], environments.data ?? [], services.data ?? [], Array.isArray(servers.data) ? servers.data : [], toHealthMap(health.data), swarm);
    const rows = tree.flatMap((project) => project.envs.flatMap((env) => env.services.map((s) => ({ s, env, project, cluster: env.clusterId ? byId.get(env.clusterId) : undefined }))));
    return {
      tree,
      rows,
      projects: projects.data ?? [],
      environments: environments.data ?? [],
      clusters: cl,
      servers: Array.isArray(servers.data) ? servers.data : [],
      clusterOf: (id: string | null | undefined) => (id ? byId.get(id) : undefined),
      isLoading: projects.isLoading || environments.isLoading || services.isLoading,
      // A failed health summary is not fatal: the tree falls back to the state nodes report.
      error: projects.error ?? environments.error ?? services.error,
    };
  }, [projects.data, environments.data, services.data, servers.data, health.data, clusters.data, projects.isLoading, environments.isLoading, services.isLoading, projects.error, environments.error, services.error]);
}
