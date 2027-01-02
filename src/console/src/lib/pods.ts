/**
 * The pods of a service: every copy a node runs of it. A service deployed in
 * place has one per node. A release rollout that starts the new release next
 * to the old one (blue-green, canary, rolling) has two until the old one
 * stops. No React, no I/O.
 */
import type { ReleaseSlot } from "../api/slots";
import type { ServiceInstance } from "../api/types";
import type { LiveState } from "../components/InstanceState";
import type { CheckStatus } from "./explorerTree";

/** How a pod's circle looks: green, orange, red, a green ring, or grey. */
type PodTone = "ok" | "warn" | "bad" | "ready" | "off";

export interface Pod {
  key: string;
  serverId: string;
  nodeName: string;
  role: "active" | "standby";
  /** `a`, `b`, or "" for a service that never ran side by side. */
  slot: string;
  /** Docker name of the container, or the systemd unit. */
  name: string;
  /** Release number; 0 when it was not deployed from a release. */
  release: number;
  /** Share of the node's traffic, 0–100. */
  weight: number;
  /** The copy that takes the node's traffic (the one actions such as Stop act on). */
  serving: boolean;
  tone: PodTone;
  /** Something is happening to it: its circle is animated. */
  busy: boolean;
  /** One or two words: running, starting, draining… */
  state: string;
  /** The same in a sentence, for the hover card. */
  why: string;
  /** Nothing runs yet, so there is nothing to open. */
  pending: boolean;
}

/** A job works on the instance: `deploying`, `stopping`… (`pending` only waits for its first deploy). */
export const busyStatus = (status: string) => status.endsWith("ing") && status !== "pending";

const STARTING = new Set(["starting", "started"]);

/** Whether a rollout is putting a copy next to another one, or is still starting one. */
export function rolling(slots: readonly ReleaseSlot[]): boolean {
  const nodes = new Set<string>();
  for (const s of slots) {
    if (nodes.has(s.server_id) || (s.weight === 0 && STARTING.has(s.state))) return true;
    nodes.add(s.server_id);
  }
  return false;
}

/**
 * The instance as its serving copy: while a new copy starts next to it, the
 * instance's status (`deploying`) is about the new copy, not about this one.
 */
export function servingInstance(i: ServiceInstance, slots: readonly ReleaseSlot[]): ServiceInstance {
  const here = slots.filter((s) => s.server_id === i.server_id);
  return here.length > 1 && here.some((s) => s.weight > 0) && i.state ? { ...i, status: "deployed", last_error: null } : i;
}

type Look = Pick<Pod, "tone" | "busy" | "state" | "why">;

/** A copy that takes traffic, or the only one: what its node reports, then its health check. */
function servingLook(i: ServiceInstance, live: LiveState, check: CheckStatus | undefined): Look {
  const look = (tone: PodTone, state: string, why = live.why): Look => ({ tone, busy: false, state, why });
  switch (live.kind) {
    case "running":
      if (check === "unhealthy") return look("bad", "unhealthy", "It runs, but its health check fails");
      if (check === "degraded") return look("warn", "degraded", "It runs, but part of its health check fails");
      return look("ok", "running", check === "healthy" ? "It runs and its health check passes" : live.why);
    case "completed":
      return look("ok", "completed");
    case "changing":
      return { tone: "warn", busy: true, state: live.label, why: live.why };
    case "stopped":
      return i.desired === "stopped" ? look("off", "stopped", "Stopped on purpose") : look("bad", live.label);
    case "failed":
      return look("bad", "failed");
    default:
      return look("off", live.label);
  }
}

/** A copy without traffic: where the rollout is with it. */
function besideLook(s: ReleaseSlot, newer: boolean): Look {
  switch (s.state) {
    case "starting":
      return { tone: "warn", busy: true, state: "starting", why: "The node is pulling and starting it" };
    case "started":
      return { tone: "warn", busy: true, state: "checking", why: "It started; Forge waits until it is ready and stable" };
    case "failed":
      return { tone: "bad", busy: false, state: "failed", why: "It did not start or never became ready; it gets no traffic" };
    case "ready":
      return newer
        ? { tone: "ready", busy: true, state: "ready", why: "Ready; traffic has not moved to it yet" }
        : { tone: "off", busy: true, state: "draining", why: "Finishing its requests; it stops next" };
    default:
      return { tone: "off", busy: false, state: s.state, why: "It gets no traffic" };
  }
}

/** The pods of one placement, the older release first. `nameOf` gives a slot's container or unit name. */
export function podsOf(i: ServiceInstance, at: { nodeName: string; live: LiveState; check?: CheckStatus }, slots: readonly ReleaseSlot[], nameOf: (slot: string) => string): Pod[] {
  const here = slots.filter((s) => s.server_id === i.server_id).sort((a, b) => a.release_number - b.release_number || a.slot.localeCompare(b.slot));
  const top = Math.max(0, ...here.map((s) => s.weight));
  const served = here.find((s) => s.weight > 0 && s.weight === top);
  const base = { serverId: i.server_id, nodeName: at.nodeName, role: i.role };
  const live = () => servingLook(i, at.live, at.check);

  if (!here.length) return [{ ...base, key: i.server_id, slot: "", name: nameOf(""), release: 0, weight: 100, serving: true, pending: at.live.kind === "not-deployed", ...live() }];

  return here.map((s) => ({
    ...base,
    key: `${i.server_id}/${s.slot}`,
    slot: s.slot,
    name: nameOf(s.slot),
    release: s.release_number,
    weight: s.weight,
    serving: s === served,
    pending: false,
    ...(s.weight > 0 ? live() : besideLook(s, !served || s.release_number >= served.release_number)),
  }));
}
