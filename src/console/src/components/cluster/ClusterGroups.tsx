// The Node groups and Scheduling tabs of a cluster (design/plans/mockups/
// cluster.html). Forge has no node-group objects or scheduling defaults: a
// group is the `group:` node tag, and each service picks its own nodes. These
// tabs show that real state in the mockup's layout; editing groups means
// editing node tags.
import { Link } from "@tanstack/react-router";
import { Activity, Plus, Server, Settings2, Tag } from "lucide-react";
import { useState } from "react";

import { useAllEnvironments, useDrainServer, useLatestMetrics } from "../../api/hooks";
import { nodeName, type Cluster, type Service, type Server as Node } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { ModeBadge, NodeLink, nodeSpecs, nodeState, Usage, usageOf } from "../infra/parts";
import { bytes, Confirm } from "../ui";
import { Card, Hint, Pill, StatusBadge } from "../ui/forge";
import { NoNodes } from "./ClusterTopology";
import { GroupChip, groupSource, useNodeGroups, groupStyle, nodeLabels, replicasOn, sampleOf, type NodeGroup } from "./groups";

const TAG_HELP = "Node groups come from the group: node tag. Set it on a node's page (Tags) or with forge nodes tags.";

/** Cores and memory of a set of nodes from their facts, e.g. "4 cores · 3.0 GiB"; `—` parts when unknown. */
function capacity(nodes: Node[], metrics: ReturnType<typeof useLatestMetrics>["data"]) {
  const specs = nodes.map((n) => nodeSpecs(n, sampleOf(metrics, n)));
  const cores = specs.reduce((a, s) => a + (s.cpus ?? 0), 0);
  const mem = specs.reduce((a, s) => a + (s.mem ?? 0), 0);

  return `${cores ? `${cores} core${cores === 1 ? "" : "s"}` : "— cores"} · ${mem ? bytes(mem) : "— memory"}`;
}

/** Average CPU and memory use of a group's online nodes; `undefined` without samples. */
function groupUsage(nodes: Node[], metrics: ReturnType<typeof useLatestMetrics>["data"]) {
  const u = nodes.map((n) => usageOf(sampleOf(metrics, n)));
  const avg = (xs: (number | undefined)[]) => {
    const v = xs.filter((x): x is number => x !== undefined);
    return v.length ? v.reduce((a, b) => a + b, 0) / v.length : undefined;
  };

  return { cpu: avg(u.map((x) => x.cpu)), mem: avg(u.map((x) => x.mem)) };
}

/** Services with replicas on any of these nodes, with the replica count there. */
function servicesIn(nodes: Node[], services: Service[]) {
  const ids = new Set(nodes.map((n) => n.id));
  return services
    .map((s) => ({ s, n: (Array.isArray(s.instances) ? s.instances : []).filter((i) => ids.has(i?.server_id)).length }))
    .filter((x) => x.n > 0)
    .sort((a, b) => a.s.name.localeCompare(b.s.name));
}

/** One card per node group, plus the ungrouped nodes. */
export function ClusterGroupsTab({ nodes, services }: { nodes: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  const envs = useAllEnvironments().data ?? [];
  const [draining, setDraining] = useState<NodeGroup>();
  const groups = useNodeGroups(nodes);
  if (!nodes.length) return <NoNodes />;

  return (
    <>
      <div className="row wrap mb">
        <span className="grow muted sm" style={{ minWidth: 0 }}>
          A node's group is its <code className="mono">group:</code> tag, e.g. <code className="mono">group:app</code>. Services pick their nodes; groups show where they run.
        </span>
        <span title={TAG_HELP}>
          <button type="button" className="btn pri sm" disabled aria-label={`Add group. ${TAG_HELP}`}>
            <Plus className="i" />
            Add group
          </button>
        </span>
      </div>
      {groups.every((g) => g.ungrouped) && (
        <div className="mb">
          <Hint icon={<Tag className="i" />}>No node in this cluster has a group yet. {TAG_HELP}</Hint>
        </div>
      )}
      <div className="grid gauto" style={{ alignItems: "start" }}>
        {groups.map((g) => {
          const labels = [...new Set(g.nodes.flatMap(nodeLabels))].sort();
          const svcs = servicesIn(g.nodes, services);
          const allDrained = g.nodes.every((n) => n.drained);
          return (
            <section key={g.key} className="card grpcard" style={groupStyle(g)} aria-label={`Group ${g.name}`}>
              <div className="hd">
                <GroupChip group={g} />
                <div className="r row wrap" style={{ gap: 4, justifyContent: "flex-end", minWidth: 0 }}>
                  {labels.map((l) => (
                    <span key={l} className="badge b-line mono trunc" title={`Tag on at least one node: ${l}`} style={{ maxWidth: 140 }}>
                      {l}
                    </span>
                  ))}
                </div>
              </div>
              <div className="bd">
                <p className="sm muted" style={{ marginTop: 0, marginBottom: 10 }}>
                  {groupSource(g)}
                </p>
                <h3>Nodes</h3>
                {g.nodes.map((n) => (
                  <div key={n.id} className="row" style={{ padding: "5px 0", minWidth: 0 }}>
                    <Server className="i faint" aria-hidden />
                    <NodeLink node={n} className="grow" />
                    <span style={{ width: 110, flex: "none" }}>
                      <Usage value={usageOf(sampleOf(metrics, n)).cpu} title="CPU" />
                    </span>
                    <StatusBadge status={nodeState(n)} />
                  </div>
                ))}
                <h3 className="mt">Services</h3>
                <div className="row wrap" style={{ gap: 4, marginTop: 6 }}>
                  {svcs.length ? (
                    svcs.map(({ s, n }) => {
                      const env = envs.find((e) => e.id === s.environment_id)?.name ?? s.environment_name;
                      return (
                        <Link key={s.id} to="/services/$serviceId" params={{ serviceId: s.id }} className="badge b-acc trunc" style={{ maxWidth: "100%" }} title={`${s.name}${env ? ` · ${env}` : ""}: ${n} replica${n === 1 ? "" : "s"} in this group`}>
                          {s.name}
                          {env ? ` · ${env}` : ""} ×{n}
                        </Link>
                      );
                    })
                  ) : (
                    <span className="xs faint">none yet</span>
                  )}
                </div>
              </div>
              <div className="pager">
                <span className="sm muted">{capacity(g.nodes, metrics)}</span>
                <span className="grow" />
                <button type="button" className="btn sm" onClick={() => setDraining(g)} title={allDrained ? "Let placement use these nodes again" : "Placement skips drained nodes; movable services move off"}>
                  {allDrained ? "Undrain" : "Drain"}
                </button>
              </div>
            </section>
          );
        })}
      </div>
      {draining && <DrainGroup key={draining.key} group={draining} services={services} onClose={() => setDraining(undefined)} />}
    </>
  );
}

/** Drains (or undrains) every node of a group, one request per node. */
function DrainGroup({ group, services, onClose }: { group: NodeGroup; services: Service[]; onClose: () => void }) {
  const drain = useDrainServer();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const undrain = group.nodes.every((n) => n.drained);
  const targets = group.nodes.filter((n) => (undrain ? n.drained : !n.drained));
  const affected = servicesIn(targets, services);
  const names = targets.map(nodeName).join(", ");

  const run = async () => {
    setBusy(true);
    let done = 0;
    try {
      for (const n of targets) {
        await drain.mutateAsync({ id: n.id, drained: !undrain });
        done += 1;
      }
      toast(`${undrain ? "Undrained" : "Drained"} ${done} node${done === 1 ? "" : "s"} in ${group.name}`);
      onClose();
    } catch (e) {
      toast(`${done ? `${done} of ${targets.length} done; ` : ""}${errorText(e)}`, "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Confirm
      open
      onOpenChange={(o) => !o && !busy && onClose()}
      title={`${undrain ? "Undrain" : "Drain"} ${group.name}?`}
      busy={busy}
      confirmLabel={undrain ? "Undrain" : "Drain"}
      onConfirm={() => void run()}
      body={
        <div className="col" style={{ gap: 6 }}>
          <p>
            {undrain ? "Placement can use" : "Drains"} {targets.length} node{targets.length === 1 ? "" : "s"}: <b>{names}</b>.
          </p>
          {undrain ? (
            <p className="muted">New placements may land on these nodes again. Nothing moves back on its own.</p>
          ) : (
            <>
              <p className="muted">What happens:</p>
              <ol className="sm" style={{ paddingLeft: 18, margin: 0 }}>
                <li>New placements skip these nodes.</li>
                <li>Movable services move to other nodes in the cluster.</li>
                <li>The nodes stay enrolled; undrain them to use them again.</li>
              </ol>
              {affected.length > 0 && (
                <p className="t-warn">
                  Runs here now: {affected.map((x) => x.s.name).join(", ")}. Expect a short interruption for single-replica services.
                </p>
              )}
            </>
          )}
        </div>
      }
    />
  );
}

/** How the cluster places services, and the capacity of each group. */
export function ClusterSchedulingTab({ cluster, nodes, services }: { cluster: Cluster; nodes: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  const swarm = cluster.mode === "swarm";
  const groups = useNodeGroups(nodes);
  const notBuilt = <span className="xs faint">Not configurable yet</span>;

  return (
    <div className="grid g2" style={{ alignItems: "start" }}>
      <Card title="Defaults" icon={<span className="hd-ic"><Settings2 className="i" /></span>}>
        <div className="setrow">
          <div className="grow">
            <b>Scheduler</b>
            <p>{swarm ? "Docker Swarm decides where container replicas run; daemons stay on the Forge scheduler." : "Each service runs on the nodes chosen in its placement: active replicas, plus optional standbys."}</p>
          </div>
          <ModeBadge mode={cluster.mode} />
        </div>
        <div className="setrow">
          <div className="grow">
            <b>Failover</b>
            <p>A standby placement takes over only when every active replica of its service is down.</p>
          </div>
          <Pill tone="line">per service</Pill>
        </div>
        <div className="setrow">
          <div className="grow">
            <b>Drained nodes</b>
            <p>Placement skips them, and movable services move off.</p>
          </div>
          <span className="sm muted">{nodes.filter((n) => n.drained).length || "none"}</span>
        </div>
        <div className="setrow">
          <div className="grow">
            <b>Default spread</b>
            <p>Spread replicas over nodes or pack them.</p>
          </div>
          {notBuilt}
        </div>
        <div className="setrow">
          <div className="grow">
            <b>Rebalance</b>
            <p>Move replicas when a node is added or recovers.</p>
          </div>
          {notBuilt}
        </div>
      </Card>
      <Card title="Capacity by group" icon={<span className="hd-ic"><Activity className="i" /></span>}>
        {groups.length ? (
          groups.map((g) => {
            const u = groupUsage(g.nodes, metrics);
            const reps = g.nodes.reduce((a, n) => a + replicasOn(services, n.id).length, 0);
            return (
              <div key={g.key} className="setrow">
                <div className="grow" style={{ minWidth: 0 }}>
                  <GroupChip group={g} />
                  <p className="trunc" title={`${capacity(g.nodes, metrics)}${u.mem !== undefined ? ` · memory ${Math.round(u.mem)}%` : ""}`}>
                    {g.nodes.length} node{g.nodes.length === 1 ? "" : "s"} · {reps} replica{reps === 1 ? "" : "s"} · {capacity(g.nodes, metrics)}
                  </p>
                </div>
                <div style={{ width: 160, flex: "none" }}>
                  <Usage value={u.cpu} title="Average CPU of the online nodes" />
                </div>
              </div>
            );
          })
        ) : (
          <p className="sm muted">No nodes yet.</p>
        )}
      </Card>
    </div>
  );
}
