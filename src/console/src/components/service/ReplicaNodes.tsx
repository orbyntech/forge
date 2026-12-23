import { Link } from "@tanstack/react-router";

import { useContainerInspect } from "../../api/hooks";
import type { TreePlacement } from "../../lib/explorerTree";
import { ago, time } from "../ui";
import { StatusBadge } from "../ui/forge";

const badgeStatus = (p: TreePlacement) =>
  p.health === "ok" ? "running" : p.health === "bad" ? "failed" : p.health === "warn" ? "degraded" : p.live.kind === "not-deployed" ? "pending" : p.health;

/**
 * Where a service runs: one box per node, and in it the replica. The node's
 * name opens the node; the replica opens its container, or the node's
 * services for a native service.
 */
export function ReplicaNodes({ placements, container, unit }: { placements: TreePlacement[]; container?: string; unit: string }) {
  return (
    <div className="topo">
      {placements.map((p) => (
        <div key={p.key} className="nodebox">
          <div className="row">
            <Link to="/nodes/$nodeId" params={{ nodeId: p.serverId }} className="trunc" title={`Open node ${p.nodeName}`}>
              <b>{p.nodeName}</b>
            </Link>
            <span className="grow" />
            <span className="xs faint">{p.instance.role}</span>
          </div>
          {!container ? (
            <Link to="/nodes/$nodeId" params={{ nodeId: p.serverId }} search={{ tab: "services" }} className="task" title={`Open the services of ${p.nodeName}`}>
              <span className="mono grow trunc">{unit}</span>
              <StatusBadge status={badgeStatus(p)} label={p.live.label} />
            </Link>
          ) : p.live.kind === "not-deployed" ? (
            <span className="task">
              <span className="mono grow trunc">{container}</span>
              <StatusBadge status={badgeStatus(p)} label={p.live.label} />
            </span>
          ) : (
            <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: p.serverId, containerId: container }} className="task" title={`Open container ${container} on ${p.nodeName}`}>
              <span className="mono grow trunc">{container}</span>
              <Since server={p.serverId} container={container} />
              <StatusBadge status={badgeStatus(p)} label={p.live.label} />
            </Link>
          )}
        </div>
      ))}
    </div>
  );
}

/** When the container started, or stopped. Nothing while the node has not answered: the badge already says how it is. */
function Since({ server, container }: { server: string; container: string }) {
  const c = useContainerInspect(server, container).data?.result;
  const at = c?.running ? c.started_at : c?.finished_at;
  if (!c || !at) return null;
  return (
    <span className="xs faint whitespace-nowrap" title={time(at)}>
      {c.running ? "started" : "stopped"} {ago(at)}
    </span>
  );
}
