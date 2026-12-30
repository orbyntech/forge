// What the Overview page says about the fleet: one state per service and the
// list of things that need someone. No React, no I/O.
import type { Alarm, Severity } from "../api/alerts";
import type { Certificate } from "../api/ingress";
import { type Server, nodeName } from "../api/types";
import { CERT_SOON_DAYS, type SiteCertificate, needsSomeone } from "./certificates";
import { type TreeEnv, type TreeProject, type TreeService, replicaProblems } from "./explorerTree";

/**
 * One word per service. `down`: none of its copies runs; `degraded`: some do
 * not run, a health check fails, or the last deploy did; `busy`: a deploy is under way; `off`:
 * stopped on purpose or never deployed; `unknown`: no node said anything.
 */
export type ServiceState = "ok" | "busy" | "degraded" | "down" | "off" | "unknown";

/** Worst first: the order of the service map and its legend. */
export const STATE_ORDER: readonly ServiceState[] = ["down", "degraded", "busy", "unknown", "off", "ok"];

export const STATE_LABEL: Record<ServiceState, string> = { ok: "Running", busy: "Deploying", degraded: "Degraded", down: "Down", off: "Stopped", unknown: "Unknown" };

export function serviceState(s: TreeService): ServiceState {
  if (s.rollout === "deploying") return "busy";
  // The swarm places its tasks; Forge knows only what was deployed.
  if (s.swarm) return "unknown";

  const wanted = s.placements.filter((p) => p.instance.role === "active" && p.instance.desired !== "stopped" && p.instance.status !== "pending");
  if (!wanted.length) return "off";

  const { down, failing } = replicaProblems(s.placements);
  if (down.length >= wanted.length) return wanted.every((p) => p.live.kind === "unknown") ? "unknown" : "down";
  // The old copies still run, but what was asked for last does not.
  return down.length || failing.length || s.rollout === "failed" ? "degraded" : "ok";
}

/** Why a service is not simply running, in a few words. */
export function serviceWhy(s: TreeService): string {
  const { down, failing } = replicaProblems(s.placements);
  const on = (xs: { node: string }[]) => xs.map((x) => x.node).join(", ");
  if (down.length) return `${down[0]?.label ?? "not running"} on ${on(down)}`;
  if (failing.length) return `health check fails on ${on(failing)}`;
  if (s.rollout === "failed") return "the last deploy failed";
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
  /** Titles of the other alarms on the same resource, worst first. */
  also?: string[];
}

interface AttentionInput {
  alarms: readonly Alarm[];
  nodes: readonly Server[];
  tree: readonly TreeProject[];
  certificates: readonly Pick<Certificate, "id" | "name" | "days_left">[];
  /** Let's Encrypt certificates, one for each endpoint and edge. */
  siteCertificates: readonly SiteCertificate[];
  /** Disk use in percent by node id. */
  disk: ReadonlyMap<string, number>;
}

const DISK_PCT = 85;
const RANK: Record<Severity, number> = { critical: 0, major: 1, warning: 2, info: 3 };

const expiry = (days: number) => (days < 0 ? "has expired" : days === 0 ? "expires today" : `expires in ${days} day${days === 1 ? "" : "s"}`);

/** What is wrong with a Let's Encrypt certificate, as a title. */
function certTitle({ kind, days = 0, uncovered }: SiteCertificate["state"]): string {
  if (kind === "failing") return "Certificate does not renew";
  if (kind === "incomplete") return `Certificate leaves out ${uncovered.length === 1 ? uncovered[0] : `${uncovered.length} domains`}`;
  return `Certificate ${expiry(days)}`;
}

/**
 * Alarms first, worst and newest on top, one entry per resource; then what no alarm speaks for:
 * offline nodes, services that do not run, full disks and certificates about
 * to expire. A resource with an alarm is not listed twice, and a service is
 * not listed for a node that is offline.
 */
export function attention({ alarms, nodes, tree, certificates, siteCertificates, disk }: AttentionInput): Attention[] {
  const firing = alarms.filter((a) => a.state === "firing").sort((a, b) => RANK[a.severity] - RANK[b.severity] || b.fired_at - a.fired_at);
  const alarmed = new Set(firing.map((a) => a.resource.id));
  const services = new Map(tree.flatMap((p) => p.envs.flatMap((e) => e.services.map((s) => [s.id, `${s.name} · ${p.name} / ${e.name}`] as const))));
  const nodeNames = new Map(nodes.map((n) => [n.id, nodeName(n)]));
  const certNames = new Map([...certificates, ...siteCertificates].map((c) => [c.id, c.name]));
  const about = (a: Alarm) => {
    // The name of a Let's Encrypt certificate already says on which node it is.
    if (a.resource.kind === "certificate") return certNames.get(a.resource.id) ?? "";
    const what = services.get(a.resource.id) ?? nodeNames.get(a.resource.id);
    const on = a.server && a.server !== a.resource.id ? nodeNames.get(a.server) : undefined;
    return [what, on && `on ${on}`].filter(Boolean).join(" ");
  };

  // One entry per resource: two rules on a stopped service are one problem.
  const perResource = new Map<string, Alarm[]>();
  for (const a of firing) {
    const key = `${a.resource.kind}:${a.resource.id}`;
    perResource.set(key, [...(perResource.get(key) ?? []), a]);
  }

  const out: Attention[] = [...perResource.values()].flatMap(([worst, ...rest]) =>
    worst
      ? {
          key: `alarm:${worst.id}`,
          kind: "alarm",
          id: worst.id,
          tone: worst.severity === "critical" || worst.severity === "major" ? "bad" : "warn",
          title: worst.title,
          detail: [about(worst), worst.recovering && "recovering"].filter(Boolean).join(" · "),
          since: Math.min(worst.fired_at, ...rest.map((a) => a.fired_at)),
          ...(rest.length ? { also: rest.map((a) => a.title) } : {}),
        }
      : [],
  );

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
        if (!failing.length && down.length && down.every((d) => d.label === "node offline")) continue;
        out.push({ key: `service:${s.id}`, kind: "service", id: s.id, tone: state === "down" ? "bad" : "warn", title: `${s.name} is ${STATE_LABEL[state].toLowerCase()}`, detail: `${p.name} / ${e.name} · ${serviceWhy(s)}` });
      }

  for (const c of certificates) {
    if (c.days_left > CERT_SOON_DAYS || alarmed.has(c.id)) continue;
    out.push({ key: `certificate:${c.id}`, kind: "certificate", id: c.id, tone: c.days_left <= 3 ? "bad" : "warn", title: `Certificate ${expiry(c.days_left)}`, detail: c.name });
  }
  for (const { id, name, state } of siteCertificates) {
    if (!needsSomeone(state) || alarmed.has(id)) continue;
    const left = state.days !== undefined && state.kind !== "soon" && state.kind !== "expired" ? ` · ${state.days} day${state.days === 1 ? "" : "s"} left` : "";
    const tone = state.tone === "bad" || (state.days ?? CERT_SOON_DAYS) <= 3 ? "bad" : "warn";
    out.push({ key: `certificate:${id}`, kind: "certificate", id, tone, title: certTitle(state), detail: `${name}${left}` });
  }

  return out.sort((a, b) => Number(a.tone === "warn") - Number(b.tone === "warn"));
}
