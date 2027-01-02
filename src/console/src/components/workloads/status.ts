// How a service is doing, in one word and in numbers.
import type { TreeService } from "../../lib/explorerTree";
import { serviceState } from "../../lib/overview";

/** Whether every active copy is a one-off task that ended well: nothing runs any more. */
function done(s: TreeService): boolean {
  const active = s.placements.filter((p) => p.instance.role === "active");
  return active.length > 0 && active.every((p) => p.live.kind === "completed");
}

/**
 * One status word for a service: rollout first (deploying, failed), then how
 * its active nodes run. When the last deploy failed but every copy is up, as
 * for the healthy services of a stack that failed, it is `deploy failed`.
 */
export function svcStatus(s: TreeService): string {
  if (s.rollout === "deploying") return "deploying";
  if (s.rollout === "failed") return s.health === "ok" ? "deploy failed" : "failed";
  if (s.pods.length && s.pods.every((p) => p.pending)) return "not deployed";
  switch (s.health) {
    case "ok":
      return done(s) ? "completed" : "running";
    case "warn":
      return "degraded";
    case "bad":
      return "failed";
    case "stopped":
      return "stopped";
    default:
      return s.swarm ? "swarm" : s.placements.length ? "unknown" : "not placed";
  }
}

/** Whether a service does what it should: it runs, or it is a task that is done. */
export const isFine = (status: string): boolean => status === "running" || status === "completed";

/** Whether someone should look at a service: the ones Overview counts as down or degraded. */
export const needsAttention = (s: TreeService): boolean => ["down", "degraded"].includes(serviceState(s));

/** Running and wanted replicas: active placements (Swarm: the configured replicas). */
export function replicasOf(s: TreeService): [number, number] {
  if (s.swarm) {
    const want = s.service.spec?.swarm?.replicas ?? 1;
    return [s.health === "ok" ? want : 0, want];
  }
  const active = s.placements.filter((p) => p.instance.role === "active");
  return [active.filter((p) => p.health === "ok").length, active.length];
}
