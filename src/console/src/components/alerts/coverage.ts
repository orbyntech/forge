// The words of a rule's coverage (D-352).
import type { MissingResource, RuleCoverage, RuleScopeKind } from "../../api/alerts";

const NOUN: Record<RuleScopeKind, [string, string]> = {
  servers: ["node", "nodes"],
  services: ["service", "services"],
  installations: ["package", "packages"],
  certificates: ["certificate", "certificates"],
};

/** What the rule's resources are called: `service` or `services`. */
export const coverageNoun = (kind: RuleScopeKind, total: number) => (NOUN[kind] ?? ["resource", "resources"])[total === 1 ? 0 : 1];

/** Why the rule sees nothing of a resource. */
export function missingText(m: MissingResource, ago: (at: number) => string): string {
  if (m.reason === "deleted") return "no longer exists";
  return m.last_at ? `last reported ${ago(m.last_at)}` : "no data yet";
}

/** Resources without data the answer does not name: too many, or the caller may not see them. */
export function hiddenCount(c: RuleCoverage): number {
  const named = new Set(c.missing.map((m) => m.resource.id)).size;
  return Math.max(0, c.total - c.reporting - named);
}
