// How a service is doing, in one word and in numbers.
import type { TreeService } from "../../lib/explorerTree";
import { serviceState } from "../../lib/overview";

/** One status word for a service: rollout first (deploying, failed), then how its active nodes run. */
export function svcStatus(s: TreeService): string {
  if (s.rollout === "deploying") return "deploying";
  if (s.rollout === "failed") return "failed";
  if (s.pods.length && s.pods.every((p) => p.pending)) return "not deployed";
  switch (s.health) {
    case "ok":
      return "running";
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
