// The Topology tab of a cluster (design/plans/mockups/cluster.html): one
// column per node group (the `group:` node tag), each node a box with its
// status, CPU and the service replicas placed on it.
import { Link } from "@tanstack/react-router";
import { Box, Cog, Layers, Server } from "lucide-react";

import { useLatestMetrics } from "../../api/hooks";
import type { Service, Server as Node } from "../../api/types";
import { NodeLink, nodeState, Usage, usageOf } from "../infra/parts";
import { Card, FEmpty, StatusBadge } from "../ui/forge";
import { GroupChip, groupSource, useNodeGroups, groupStyle, replicasOn, sampleOf } from "./groups";

const RUNTIME_ICON: Record<string, typeof Box> = { systemd: Cog, "compose-service": Layers };

/** Nodes grouped into columns, each with the replicas it runs. */
export function ClusterTopology({ nodes, services }: { nodes: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  const groups = useNodeGroups(nodes);
  if (!nodes.length) return <NoNodes />;

  return (
    <div className="grid gauto" style={{ alignItems: "start" }}>
      {groups.map((g) => (
        <section key={g.key} className="card grpcard" style={groupStyle(g)} aria-label={`Group ${g.name}`}>
          <div className="hd">
            <GroupChip group={g} />
            <span className="xs faint trunc" title={groupSource(g)}>
              {groupSource(g)}
            </span>
          </div>
          <div className="bd topo">
            {g.nodes.map((n) => {
              const reps = replicasOn(services, n.id);
              return (
                <div key={n.id} className="nodebox">
                  <div className="row" style={{ minWidth: 0 }}>
                    <NodeLink node={n} className="nm grow" />
                    {n.role === "control" && <span className="badge b-acc">control</span>}
                    <StatusBadge status={nodeState(n)} />
                  </div>
                  <div className="mt">
                    <Usage value={usageOf(sampleOf(metrics, n)).cpu} title="CPU" />
                  </div>
                  {reps.map((r) => {
                    const Icon = RUNTIME_ICON[r.service.runtime] ?? Box;
                    return (
                      <Link key={`${r.service.id}:${r.index}`} to="/services/$serviceId" params={{ serviceId: r.service.id }} className="task" title={`${r.service.name} · replica ${r.index}${r.standby ? " · standby" : ""}`}>
                        <Icon className="i" aria-hidden />
                        <span className="grow trunc">{r.service.name}</span>
                        {r.standby && <span className="xs faint">standby</span>}
                        <span className="xs faint mono">#{r.index}</span>
                      </Link>
                    );
                  })}
                  {!reps.length && <div className="xs faint mt">no replicas here</div>}
                </div>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
}

/** The empty state of the node-based tabs. */
export function NoNodes() {
  return (
    <Card>
      <FEmpty icon={<Server className="i" />} title="No nodes in this cluster" action={<Link to="/nodes/add" className="btn sm pri">Add a node</Link>}>
        Add an existing node from the Nodes tab, or onboard a new one.
      </FEmpty>
    </Card>
  );
}
