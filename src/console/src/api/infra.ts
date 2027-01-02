// Fleet views of the Infrastructure pages (clusters, nodes, networks, Docker):
// node interfaces from facts, combined connectivity (`GET /connectivity`), the
// fleet container list (`GET /docker/containers`), cluster region and the
// guided cluster setup. Every reader normalizes, so an older server renders.
import { useQuery } from "@tanstack/react-query";

import type { FabricSpec } from "../components/fabric/FabricForm";
import { ApiError, api, get, post } from "./client";
import { type ContainerCallBody, type ContainerSummary, containerCall, useAction } from "./hooks";
import { keys } from "./keys";
import type { Cluster, ClusterMode, Server } from "./types";
import { shortId } from "../lib/shortId";

const enc = encodeURIComponent;
type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown) => (typeof v === "string" ? v : "");
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** Query keys of the fleet views. */
const infraKeys = {
  connectivity: (cluster: string | undefined) => ["fleet-connectivity", cluster ?? "all"] as const,
  dockerAll: ["fleet-docker"] as const,
  docker: (cluster: string | undefined, node: string | undefined) => ["fleet-docker", cluster ?? "", node ?? ""] as const,
};

/** True for a 404/405: this server does not have the endpoint yet. */
const missing = (e: unknown) => e instanceof ApiError && (e.status === 404 || e.status === 405);

// ------------------------------------------------------------------ interfaces

/** One IPv4 interface address a node reported in its facts. */
export interface NodeInterface {
  name: string;
  address: string;
  prefix?: number;
  /** The network the address is on (`192.0.2.0/24`), when the prefix is known. */
  cidr?: string;
}

/** `a.b.c.d/p` of the network an address is on; `undefined` when unusable. */
function cidrOf(address: string, prefix?: number): string | undefined {
  const parts = address.split(".").map(Number);
  if (parts.length !== 4 || parts.some((p) => !Number.isInteger(p) || p < 0 || p > 255)) return undefined;
  if (prefix === undefined || !Number.isInteger(prefix) || prefix < 0 || prefix > 32) return undefined;
  const ip = ((parts[0]! << 24) >>> 0) + (parts[1]! << 16) + (parts[2]! << 8) + parts[3]!;
  const mask = prefix === 0 ? 0 : (0xffffffff << (32 - prefix)) >>> 0;
  const net = (ip & mask) >>> 0;
  return `${net >>> 24}.${(net >>> 16) & 255}.${(net >>> 8) & 255}.${net & 255}/${prefix}`;
}

/** A node's interface addresses from its facts; `[]` when the agent reported none. */
export function nodeInterfaces(n: Pick<Server, "facts"> | null | undefined): NodeInterface[] {
  const f = obj(n?.facts);
  return arr((f as Obj).interfaces).flatMap((x) => {
    const i = obj(x);
    const address = str(i.address);
    if (!address) return [];
    const prefix = num(i.prefix);
    return [{ name: str(i.interface) || str(i.name) || "—", address, prefix, cidr: cidrOf(address, prefix) }];
  });
}

// ------------------------------------------------------------------ connectivity

/** One probe result between two nodes (node ids). */
export interface FleetLink {
  from: string;
  to: string;
  ok: boolean;
  latency_ms?: number;
  checked_at?: number;
}

interface FleetConnectivity {
  links: FleetLink[];
  /** False when the server has no `/connectivity` endpoint yet. */
  supported: boolean;
}

/** The latest per-node probe results combined (`GET /connectivity?cluster=`). A failed request is an error; a missing endpoint is `supported: false`. */
export const useFleetConnectivity = (cluster?: string) =>
  useQuery({
    queryKey: infraKeys.connectivity(cluster),
    queryFn: async (): Promise<FleetConnectivity> => {
      try {
        const r = obj(await get<unknown>(`/api/v1/connectivity${cluster ? `?cluster=${enc(cluster)}` : ""}`));
        const links = arr(r.links).flatMap((x) => {
          const l = obj(x);
          const from = str(l.from);
          const to = str(l.to);
          if (!from || !to) return [];
          return [{ from, to, ok: l.ok === true, latency_ms: num(l.latency_ms), checked_at: num(l.checked_at) }];
        });
        return { links, supported: true };
      } catch (e) {
        if (missing(e)) return { links: [], supported: false };
        throw e;
      }
    },
    retry: false,
    staleTime: 20_000,
    refetchInterval: 60_000,
  });

// ------------------------------------------------------------------ fleet containers

/** One node's answer in the fleet container list. */
interface FleetContainerNode {
  node_id: string;
  node_name: string;
  ok: boolean;
  error?: string;
  containers: ContainerSummary[];
}

interface FleetContainers {
  nodes: FleetContainerNode[];
  /** False when the server has no `/docker/containers` endpoint yet. */
  supported: boolean;
}

/** Normalizes one `docker ps` row from any agent version. */
function normContainer(v: unknown): ContainerSummary | null {
  const c = obj(v);
  const id = str(c.id);
  if (!id) return null;
  const labels = Object.fromEntries(Object.entries(obj(c.labels)).filter((e): e is [string, string] => typeof e[1] === "string"));
  return {
    id,
    name: str(c.name).replace(/^\//, "") || id.slice(0, 12),
    image: str(c.image),
    state: str(c.state) || "unknown",
    status: str(c.status),
    created: num(c.created) ?? 0,
    ports: arr(c.ports).filter((p): p is string => typeof p === "string"),
    labels,
  };
}

/** Containers on every Docker node of the fleet or a cluster, fanned out by the server. */
export const useFleetContainers = (cluster?: string, node?: string) =>
  useQuery({
    queryKey: infraKeys.docker(cluster, node),
    queryFn: async (): Promise<FleetContainers> => {
      const q = new URLSearchParams();
      if (cluster) q.set("cluster", cluster);
      if (node) q.set("node", node);
      try {
        const r = obj(await get<unknown>(`/api/v1/docker/containers${q.size ? `?${q}` : ""}`));
        const nodes = arr(r.nodes).flatMap((x) => {
          const n = obj(x);
          const node_id = str(n.node_id);
          if (!node_id) return [];
          return [
            {
              node_id,
              node_name: str(n.node_name) || shortId(node_id),
              ok: n.ok !== false,
              error: str(n.error) || undefined,
              containers: arr(n.containers).map(normContainer).filter((c): c is ContainerSummary => c !== null),
            },
          ];
        });
        return { nodes, supported: true };
      } catch (e) {
        if (missing(e)) return { nodes: [], supported: false };
        throw e;
      }
    },
    retry: false,
    staleTime: 10_000,
    refetchInterval: 30_000,
  });

/** Start, stop or restart one container; refreshes the node's lists and the fleet view. */
export const useFleetContainerAction = (server: string) =>
  useAction((b: ContainerCallBody) => containerCall<unknown>(server, b), [keys.containers(server), infraKeys.dockerAll, keys.jobs]);

// ------------------------------------------------------------------ clusters

/** Sets a cluster's region (`PATCH /clusters/{id}`); empty clears it. */
export const useSetClusterRegion = () =>
  useAction(({ id, region }: { id: string; region: string }) => api<unknown>("PATCH", `/api/v1/clusters/${enc(id)}`, { region: region.trim() || null }), [keys.clusters]);

/** What the New cluster page creates. */
export interface ClusterSetup {
  name: string;
  description: string;
  region: string;
  mode: ClusterMode;
  /**
   * Enrolled nodes to move into the cluster. `environment_id` is the node's
   * current environment, sent back on the move because the server's assign
   * treats a missing one as "none" and would clear it.
   */
  members: { id: string; name: string; environment_id: string | null }[];
  /** The cluster network; `null` skips it. */
  fabric: FabricSpec | null;
}

/** One step of the setup and how it went. */
export interface SetupStep {
  label: string;
  state: "todo" | "run" | "ok" | "fail";
  error?: string;
}

/** The steps a setup runs, in order (the page lists them before Create). */
export function setupSteps(s: ClusterSetup): string[] {
  return [
    `Create cluster “${s.name.trim()}” (${s.mode === "swarm" ? "Swarm" : "native"})`,
    ...(s.region.trim() ? [`Set region ${s.region.trim()}`] : []),
    ...s.members.map((m) => `Move ${m.name} into the cluster`),
    ...(s.fabric ? [`Create the cluster network ${s.fabric.subnet}`] : []),
  ];
}

/**
 * Creates a cluster and then runs the optional steps (region, members,
 * network) one by one, reporting each through `onStep`. Not atomic: a failed
 * optional step leaves the cluster in place and the page says which step failed
 * (each can be redone on the cluster page). Resolves with the cluster id.
 */
export const useCreateClusterSetup = () =>
  useAction(
    async ({ setup, onStep }: { setup: ClusterSetup; onStep: (i: number, state: SetupStep["state"], error?: string) => void }): Promise<string> => {
      onStep(0, "run");
      let c: Cluster;
      try {
        c = await post<Cluster>(`/api/v1/clusters`, { name: setup.name.trim(), description: setup.description.trim(), environment_id: null, mode: setup.mode });
        onStep(0, "ok");
      } catch (e) {
        onStep(0, "fail", e instanceof Error ? e.message : String(e));
        throw e;
      }
      const rest: (() => Promise<unknown>)[] = [
        ...(setup.region.trim() ? [() => api("PATCH", `/api/v1/clusters/${enc(c.id)}`, { region: setup.region.trim() })] : []),
        ...setup.members.map((m) => () => api("PATCH", `/api/v1/servers/${enc(m.id)}`, { cluster_id: c.id, environment_id: m.environment_id })),
        ...(setup.fabric ? [() => api("PUT", `/api/v1/clusters/${enc(c.id)}/fabric`, { spec: setup.fabric, pins: [] })] : []),
      ];
      for (const [i, run] of rest.entries()) {
        onStep(i + 1, "run");
        try {
          await run();
          onStep(i + 1, "ok");
        } catch (e) {
          onStep(i + 1, "fail", e instanceof Error ? e.message : String(e));
        }
      }
      return c.id;
    },
    [keys.clusters, keys.servers, keys.serverAll, ["fabric"], keys.jobs],
  );
