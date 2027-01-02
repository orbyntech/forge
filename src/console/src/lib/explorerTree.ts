/**
 * Pure tree logic for the workload pages: build the
 * Project → Environment → Service hierarchy from the flat API lists,
 * with health and rollout rolled up. No React, no I/O.
 */
import type { Project, Service, ServiceInstance, Environment, Server } from "../api/types";
import { RUNNING_STATES, isUp, liveState, type LiveState } from "../components/InstanceState";
import { copyNameOf } from "../components/service-editor/sections";
import { busyStatus, podsOf, servingInstance, type Pod } from "./pods";
import { shortId } from "./shortId";

/** Running state of a service or placement, kept apart from rollout state. */
type RunHealth = "ok" | "warn" | "bad" | "stopped" | "unknown";
/** Health-check status of one placement, from `GET /services/health-summary`. */
export type CheckStatus = "healthy" | "degraded" | "unhealthy" | "unknown";
/** `serviceId → serverId → status`. */
export type HealthMap = ReadonlyMap<string, ReadonlyMap<string, CheckStatus>>;
/** Rollout state: whether a deploy is in flight or failed. Never merged into `RunHealth`. */
type Rollout = "idle" | "deploying" | "failed";

interface TreePlacement {
  key: string;
  serverId: string;
  nodeName: string;
  instance: ServiceInstance;
  /** What the node last reported (running, stopped, …), the same as the service page's State column. */
  live: LiveState;
  /** Health-check status, when the summary has one for this node. */
  check?: CheckStatus;
  health: RunHealth;
}
export interface TreeService {
  kind: "service";
  key: string;
  id: string;
  name: string;
  runtime: string;
  service: Service;
  placements: TreePlacement[];
  /** Every copy its nodes run, two on a node while a rollout replaces one. Empty in a Docker Swarm cluster. */
  pods: Pod[];
  health: RunHealth;
  rollout: Rollout;
  /** Runs in a Docker Swarm cluster: the swarm places its tasks, so it has no placements. */
  swarm: boolean;
}
export interface TreeEnv {
  kind: "env";
  key: string;
  id: string;
  name: string;
  clusterId: string | null;
  protected: boolean;
  services: TreeService[];
  health: RunHealth;
}
export interface TreeProject {
  kind: "project";
  key: string;
  /** `null` for the synthetic **Unassigned** bucket of legacy environments. */
  id: string | null;
  name: string;
  description: string;
  envs: TreeEnv[];
  health: RunHealth;
}

const UNASSIGNED_KEY = "project:unassigned";

/**
 * One dot per placement. A stopped service is `stopped`, not a failure, even
 * though its checks fail; a failed unit is `bad`. While it runs, health checks
 * decide when they have evidence, otherwise the reported state.
 */
function placementHealth(i: ServiceInstance, check?: CheckStatus, live: LiveState = liveState(i, undefined)): RunHealth {
  if (live.kind === "stopped") return i.state === "missing" ? "bad" : "stopped";
  if (live.kind === "not-deployed") return "stopped";
  if (live.kind === "completed") return "ok";
  if (live.kind === "failed") return "bad";
  if (live.kind === "node-offline") return "unknown";
  if (check === "healthy") return "ok";
  if (check === "degraded") return "warn";
  if (check === "unhealthy") return "bad";
  if (i.state === "failed") return "bad";
  if (i.state && RUNNING_STATES.has(i.state)) return "ok";
  return "unknown";
}

function placementRollout(i: ServiceInstance): Rollout {
  if (i.status === "failed") return "failed";
  if (busyStatus(i.status)) return "deploying";
  return "idle";
}

/** Worst child wins; no children is `unknown`. */
function rollupHealth(hs: RunHealth[]): RunHealth {
  if (hs.includes("bad")) return "bad";
  if (hs.includes("warn")) return "warn";
  if (hs.length > 0 && hs.every((h) => h === "ok")) return "ok";
  if (hs.length > 0 && hs.every((h) => h === "stopped")) return "stopped";
  return "unknown";
}

function rollupRollout(rs: Rollout[]): Rollout {
  if (rs.includes("failed")) return "failed";
  if (rs.includes("deploying")) return "deploying";
  return "idle";
}

const byName = <T extends { name: string }>(a: T, b: T) => a.name.localeCompare(b.name);

export function buildTree(projects: Project[], environments: Environment[], services: Service[], servers: Server[], health: HealthMap = new Map(), swarmClusters: ReadonlySet<string> = new Set()): TreeProject[] {
  const swarmEnvs = new Set(environments.filter((e) => e.cluster_id && swarmClusters.has(e.cluster_id)).map((e) => e.id));
  const nodeName = new Map(servers.map((s) => [s.id, s.display_name || s.hostname]));
  const nodeById = new Map(servers.map((s) => [s.id, s]));
  const envName = new Map(environments.map((e) => [e.id, e.name]));
  const servicesByEnv = new Map<string, Service[]>();
  for (const a of services) servicesByEnv.set(a.environment_id, [...(servicesByEnv.get(a.environment_id) ?? []), a]);

  const service = (a: Service): TreeService => {
    // A service appears once; each instance is a placement on that one row.
    const placements = a.instances
      .map((i): TreePlacement => {
        const own = servingInstance(i, a.slots);
        const live = liveState(own, nodeById.get(i.server_id));
        const check = health.get(a.id)?.get(i.server_id);
        return { key: `placement:${a.id}:${i.server_id}`, serverId: i.server_id, nodeName: nodeName.get(i.server_id) ?? shortId(i.server_id), instance: i, live, check, health: placementHealth(own, check, live) };
      })
      .sort((x, y) => (x.instance.role === y.instance.role ? x.nodeName.localeCompare(y.nodeName) : x.instance.role === "active" ? -1 : 1));
    const name = (slot: string) => copyNameOf(a, slot, envName.get(a.environment_id));
    const pods = placements.flatMap((p) => podsOf(p.instance, p, a.slots, name));
    // A new copy next to one that serves is a rollout; the copy that serves still decides the health.
    const starting = pods.some((p) => !p.serving && p.busy && p.tone === "warn");
    return {
      kind: "service",
      key: `service:${a.id}`,
      id: a.id,
      name: a.name,
      runtime: a.runtime,
      service: a,
      placements,
      pods,
      health: rollupHealth(placements.filter((p) => p.instance.role === "active").map((p) => p.health)),
      rollout: starting ? "deploying" : rollupRollout(a.instances.map((i) => placementRollout(servingInstance(i, a.slots)))),
      swarm: swarmEnvs.has(a.environment_id),
    };
  };
  const env = (n: Environment): TreeEnv => {
    const services = (servicesByEnv.get(n.id) ?? []).map(service).sort(byName);
    return { kind: "env", key: `env:${n.id}`, id: n.id, name: n.name, clusterId: n.cluster_id, protected: n.protected, services, health: rollupHealth(services.map((s) => s.health)) };
  };

  const envsByProject = new Map<string | null, Environment[]>();
  for (const n of environments) {
    const g = n.project_id && projects.some((x) => x.id === n.project_id) ? n.project_id : null;
    envsByProject.set(g, [...(envsByProject.get(g) ?? []), n]);
  }
  const mk = (id: string | null, key: string, name: string, description: string): TreeProject => {
    const envs = (envsByProject.get(id) ?? []).map(env).sort(byName);
    return { kind: "project", key, id, name, description, envs, health: rollupHealth(envs.map((e) => e.health)) };
  };
  const tree = projects.map((g) => mk(g.id, `project:${g.id}`, g.name, g.description)).sort(byName);
  if (envsByProject.has(null)) tree.push(mk(null, UNASSIGNED_KEY, "Unassigned", "Environments without a project"));
  return tree;
}

/** What the service page's replica banner reports. */
interface ReplicaProblems {
  /** Active, deployed, meant to run, but the node reports it is not running. */
  down: { node: string; label: string }[];
  /** Running, but its health check is degraded or unhealthy. */
  failing: { node: string; check: CheckStatus }[];
}

/**
 * Splits a service's placements into those that are not running and those
 * that run but fail their health check. Placements that are standby, not
 * deployed yet, stopped on purpose or mid-job count as neither, so the
 * banner never calls a running replica "not running".
 */
export function replicaProblems(placements: readonly TreePlacement[]): ReplicaProblems {
  const out: ReplicaProblems = { down: [], failing: [] };
  for (const p of placements) {
    const i = p.instance;
    if (i.role !== "active" || i.desired === "stopped" || i.status === "pending" || p.live.kind === "changing") continue;
    if (!isUp(p.live)) out.down.push({ node: p.nodeName, label: p.live.label });
    else if (p.check === "degraded" || p.check === "unhealthy") out.failing.push({ node: p.nodeName, check: p.check });
  }
  return out;
}
