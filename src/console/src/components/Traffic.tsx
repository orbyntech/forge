import { ArrowDown, ArrowUp } from "lucide-react";

import type { NodeFlow } from "../api/traffic";
import { bytesRate } from "../lib/format";

export { bytesRate };

/** Compact "↓ to · ↑ from" cell for a node (what edges send it / get back). */
export function NodeTrafficCell({ flow }: { flow?: NodeFlow }) {
  if (!flow || flow.to_bps + flow.from_bps === 0) return <span className="text-xs text-faint">—</span>;
  return (
    <span className="inline-flex flex-col font-mono text-2xs leading-tight tabular-nums" title={`Through the edges, last minute: ${flow.requests} requests · to this node ${bytesRate(flow.to_bps)} · back ${bytesRate(flow.from_bps)}`}>
      <span className="inline-flex items-center gap-0.5 text-accent">
        <ArrowDown className="size-3" />
        {bytesRate(flow.to_bps)}
      </span>
      <span className="inline-flex items-center gap-0.5 text-muted">
        <ArrowUp className="size-3" />
        {bytesRate(flow.from_bps)}
      </span>
    </span>
  );
}
