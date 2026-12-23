// Pure view logic of the stack pages: a container's status line and the
// preview findings shown above the node groups. No React, no I/O.
import type { Finding, Preview, ServiceState } from "../../api/stacks";
import { upFor } from "../../lib/format";

/**
 * The line under a container's state chip. Running: `up 4h 12m`, computed
 * from the start time so it stays right (Docker's own `Status` text is read
 * once per `compose ps` and goes stale). Otherwise the exit code. Empty when
 * there is nothing reliable to say (an older agent sends no start time).
 */
export function statusLine(row: Pick<ServiceState, "state" | "exit_code" | "started_at">, now = Date.now()): string {
  if (row.state === "running") return upFor(row.started_at, now) ?? "";
  return row.exit_code !== null && row.exit_code !== undefined ? `exit ${row.exit_code}` : "";
}

const same = (a: Finding, b: Finding) => a.service === b.service && a.severity === b.severity && a.message === b.message;

/**
 * Stack-wide findings that no node group shows already. The server repeats
 * each node's general findings (no service) at the top; showing both printed
 * the same note twice, so a top finding is shown only when no node has it.
 */
export function topFindings(preview: Pick<Preview, "findings" | "nodes"> | null | undefined): Finding[] {
  const top = Array.isArray(preview?.findings) ? preview.findings : [];
  const nodes = Array.isArray(preview?.nodes) ? preview.nodes : [];
  const onNodes = nodes.flatMap((n) => (Array.isArray(n.findings) ? n.findings : []).filter((f) => !f.service));
  return top.filter((f) => !onNodes.some((g) => same(f, g)));
}
