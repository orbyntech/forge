// What the Overview page says about the fleet: one state per service and the
// list of things that need someone. No React, no I/O.
import type { Alarm, Severity } from "../api/alerts";
import type { Certificate } from "../api/ingress";
import { type Server, nodeName } from "../api/types";
import { type TreeEnv, type TreeProject, type TreeService, replicaProblems } from "./explorerTree";

/**
 * One word per service. `down`: none of its copies runs; `degraded`: some do
 * not run, or a health check fails; `busy`: a deploy is under way; `off`:
 * stopped on purpose or never deployed; `unknown`: no node said anything.
 */
export type ServiceState = "ok" | "busy" | "degraded" | "down" | "off" | "unknown";

/** Worst first: the order of the service map and its legend. */
export const STATE_ORDER: readonly ServiceState[] = ["down", "degraded", "busy", "unknown", "off", "ok"];

export const STATE_LABEL: Record<ServiceState, string> = { ok: "Running", busy: "Deploying", degraded: "Degraded", down: "Down", off: "Stopped", unknown: "Unknown" };

function serviceState(s: TreeService): ServiceState {
  if (s.rollout === "deploying") return "busy";
  // The swarm places its tasks; Forge knows only what was deployed.
  if (s.swarm) return "unknown";

  const wanted = s.placements.filter((p) => p.instance.role === "active" && p.instance.desired !== "stopped" && p.instance.status !== "pending");
  if (!wanted.length) return "off";

  const { down, failing } = replicaProblems(s.placements);
  if (down.length >= wanted.length) return wanted.every((p) => p.live.kind === "unknown") ? "unknown" : "down";
  return down.length || failing.length ? "degraded" : "ok";
}

/** Why a service is not simply running, in a few words. */
export function serviceWhy(s: TreeService): string {
  const { down, failing } = replicaProblems(s.placements);
  const on = (xs: { node: string }[]) => xs.map((x) => x.node).join(", ");
  if (down.length) return `${down[0]?.label ?? "not running"} on ${on(down)}`;
  if (failing.length) return `health check fails on ${on(failing)}`;
  return "";
}

export interface StatedService {
  s: TreeService;
  state: ServiceState;
}

/** An environment's services, the ones with problems first. */
export const envServices = (env: TreeEnv): StatedService[] =>
  env.services.map((s) => ({ s, state: serviceState(s) })).sort((a, b) => STATE_ORDER.indexOf(a.state) - STATE_ORDER.indexOf(b.state) || a.s.name.localeCompare(b.s.name));

/** Whether the service counts as running; one that is being deployed does. */
export const isRunning = (s: ServiceState) => s === "ok" || s === "busy";

/** Sorts projects: 0 with a service down, 1 with a degraded one, 2 otherwise. */
export function projectRank(p: TreeProject): number {
  const states = p.envs.flatMap((e) => e.services.map(serviceState));
  if (states.includes("down")) return 0;
  return states.includes("degraded") ? 1 : 2;
}

export function countStates(tree: readonly TreeProject[]): Record<ServiceState, number> {
  const n: Record<ServiceState, number> = { ok: 0, busy: 0, degraded: 0, down: 0, off: 0, unknown: 0 };
  for (const p of tree) for (const e of p.envs) for (const s of e.services) n[serviceState(s)]++;
  return n;
}

/** Something that needs someone, with where to go. */
export interface Attention {
  key: string;
  kind: "alarm" | "node" | "service" | "certificate" | "disk";
  id: string;
  tone: "bad" | "warn";
  title: string;
  detail: string;
  /** When it began, epoch ms. */
  since?: number;
}

interface AttentionInput {
  alarms: readonly Alarm[];
  nodes: readonly Server[];
  tree: readonly TreeProject[];
  certificates: readonly Pick<Certificate, "id" | "name" | "days_left">[];
  /** Disk use in percent by node id. */
  disk: ReadonlyMap<string, number>;
}

const CERT_DAYS = 14;
const DISK_PCT = 85;
const RANK: Record<Severity, number> = { critical: 0, major: 1, warning: 2, info: 3 };

/**
 * Alarms first, worst and newest on top; then what no alarm speaks for:
 * offline nodes, services that do not run, full disks and certificates about
 * to expire. A resource with an alarm is not listed twice, and a service is
 * not listed for a node that is offline.
 */
export function attention({ alarms, nodes, tree, certificates, disk }: AttentionInput): Attention[] {
  const firing = alarms.filter((a) => a.state === "firing").sort((a, b) => RANK[a.severity] - RANK[b.severity] || b.fired_at - a.fired_at);
  const alarmed = new Set(firing.map((a) => a.resource.id));
  const services = new Map(tree.flatMap((p) => p.envs.flatMap((e) => e.services.map((s) => [s.id, `${s.name} · ${p.name} / ${e.name}`] as const))));
  const nodeNames = new Map(nodes.map((n) => [n.id, nodeName(n)]));
  const about = (a: Alarm) => {
    const what = services.get(a.resource.id) ?? nodeNames.get(a.resource.id);
    const on = a.server && a.server !== a.resource.id ? nodeNames.get(a.server) : undefined;
    return [what, on && `on ${on}`].filter(Boolean).join(" ");
  };

  const out: Attention[] = firing.map((a) => ({
    key: `alarm:${a.id}`,
    kind: "alarm",
    id: a.id,
    tone: a.severity === "critical" || a.severity === "major" ? "bad" : "warn",
    title: a.title,
    detail: about(a),
    since: a.fired_at,
  }));

  for (const n of nodes) {
    if (n.status === "offline" && !alarmed.has(n.id)) out.push({ key: `node:${n.id}`, kind: "node", id: n.id, tone: "bad", title: `${nodeName(n)} is offline`, detail: "Its agent does not answer", since: n.last_seen_at ?? undefined });
    const used = disk.get(n.id);
    if (n.status === "online" && used !== undefined && used >= DISK_PCT && !alarmed.has(n.id)) out.push({ key: `disk:${n.id}`, kind: "disk", id: n.id, tone: used >= 95 ? "bad" : "warn", title: `${nodeName(n)} disk is ${Math.round(used)}% full`, detail: "Free space or add a volume" });
  }

  for (const p of tree)
    for (const e of p.envs)
      for (const s of e.services) {
        const state = serviceState(s);
        if ((state !== "down" && state !== "degraded") || alarmed.has(s.id)) continue;
        const { down, failing } = replicaProblems(s.placements);
        if (!failing.length && down.every((d) => d.label === "node offline")) continue;
        out.push({ key: `service:${s.id}`, kind: "service", id: s.id, tone: state === "down" ? "bad" : "warn", title: `${s.name} is ${STATE_LABEL[state].toLowerCase()}`, detail: `${p.name} / ${e.name} · ${serviceWhy(s)}` });
      }

  for (const c of certificates) {
    if (c.days_left > CERT_DAYS || alarmed.has(c.id)) continue;
    const when = c.days_left < 0 ? "has expired" : c.days_left === 0 ? "expires today" : `expires in ${c.days_left} day${c.days_left === 1 ? "" : "s"}`;
    out.push({ key: `certificate:${c.id}`, kind: "certificate", id: c.id, tone: c.days_left <= 3 ? "bad" : "warn", title: `Certificate ${when}`, detail: c.name });
  }

  return out.sort((a, b) => Number(a.tone === "warn") - Number(b.tone === "warn"));
}
