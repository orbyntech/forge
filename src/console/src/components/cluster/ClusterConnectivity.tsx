// The top of a cluster's Networking tab (design/plans/mockups/cluster.html):
// group × group connectivity from the combined node probes (`GET
// /connectivity`), with a per-node view, and the environments that share the
// cluster network.
import { Link } from "@tanstack/react-router";
import { Network, Waypoints } from "lucide-react";

import { useClusterFabric } from "../../api/fabric";
import { useAllEnvironments, useProjects } from "../../api/hooks";
import { useFleetConnectivity, type FleetLink } from "../../api/infra";
import type { Cluster, Service, Server as Node } from "../../api/types";
import { usePref } from "../../app/prefs";
import { meshNetworkName } from "../fabric/subnet";
import { ConnectivityMatrix, linkBetween } from "../infra/ConnectivityMatrix";
import { EnvLink } from "../infra/parts";
import { ErrorNote, Skeleton } from "../ui";
import { Card, Hint } from "../ui/forge";
import { GroupChip, useNodeGroups, type NodeGroup } from "./groups";

type View = "groups" | "nodes";

/** Every probed link between two groups (each node pair once), summarized. */
function cellOf(a: NodeGroup, b: NodeGroup, links: FleetLink[]) {
  let ok = 0;
  let down = 0;
  let pairs = 0;
  const ms: number[] = [];
  const seen = new Set<string>();
  for (const x of a.nodes) {
    for (const y of b.nodes) {
      const key = [x.id, y.id].sort().join("|");
      if (x.id === y.id || seen.has(key)) continue;
      seen.add(key);
      pairs += 1;
      const l = linkBetween(links, x.id, y.id);
      if (!l) continue;
      if (l.ok) {
        ok += 1;
        if (l.latency_ms !== undefined) ms.push(l.latency_ms);
      } else down += 1;
    }
  }

  return { ok, down, pairs, avg: ms.length ? ms.reduce((s, v) => s + v, 0) / ms.length : undefined };
}

const fmtMs = (v: number) => (v < 10 ? v.toFixed(1) : String(Math.round(v)));

/** Group × group matrix: average latency, links down, or not probed. */
function GroupMatrix({ groups, links }: { groups: NodeGroup[]; links: FleetLink[] }) {
  return (
    <div className="tscroll">
      <table className="mx" aria-label="Group to group connectivity">
        <thead>
          <tr>
            <th />
            {groups.map((g) => (
              <th key={g.key} scope="col">
                <GroupChip group={g} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {groups.map((a) => (
            <tr key={a.key}>
              <th scope="row" className="rh">
                <GroupChip group={a} />
              </th>
              {groups.map((b) => {
                const c = cellOf(a, b, links);
                const what = `${a.name} → ${b.name}`;
                if (!c.pairs) return <td key={b.key} className="self" title={a === b ? "One node: nothing to probe inside the group" : "same group"} />;
                if (!c.ok && !c.down) return <td key={b.key} className="na" title={`${what}: not probed yet`}>—</td>;
                if (c.down)
                  return (
                    <td key={b.key} className="bad" title={`${what}: ${c.down} of ${c.pairs} link${c.pairs === 1 ? "" : "s"} down`}>
                      ✕ {c.down}
                    </td>
                  );
                return (
                  <td key={b.key} className={`ok ${c.avg !== undefined && c.avg > 20 ? "slow" : ""}`} title={`${what}: ${c.ok} of ${c.pairs} link${c.pairs === 1 ? "" : "s"} reachable${c.avg !== undefined ? `, average ${fmtMs(c.avg)} ms` : ""}`}>
                    {c.avg === undefined ? "ok" : `${fmtMs(c.avg)}ms`}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="legend xs muted mt">
        <span className="row">
          <span className="dot t-ok" />
          healthy · avg latency
        </span>
        <span className="row">
          <span className="dot t-warn" />
          slow (over 20 ms)
        </span>
        <span className="row">
          <span className="dot t-bad" />
          links down
        </span>
        <span className="row">
          <span className="dot" />
          not probed
        </span>
      </div>
    </div>
  );
}

/** Group (or node) connectivity, from the latest probe of each node. */
export function ClusterConnectivity({ clusterId, nodes }: { clusterId: string; nodes: Node[] }) {
  const conn = useFleetConnectivity(clusterId);
  const [view, setView] = usePref<View>("forge.cluster.connectivity", (r) => (r === "nodes" ? "nodes" : "groups"));
  const groups = useNodeGroups(nodes);

  return (
    <Card
      title={view === "groups" ? "Group connectivity" : "Node connectivity"}
      icon={<span className="hd-ic"><Waypoints className="i" /></span>}
      aside={
        <div className="seg" role="group" aria-label="Connectivity view">
          <button type="button" className={view === "groups" ? "on" : ""} aria-pressed={view === "groups"} onClick={() => setView("groups")}>
            Groups
          </button>
          <button type="button" className={view === "nodes" ? "on" : ""} aria-pressed={view === "nodes"} onClick={() => setView("nodes")}>
            Nodes
          </button>
        </div>
      }
    >
      {conn.error ? (
        <ErrorNote error={conn.error} />
      ) : conn.isLoading ? (
        <Skeleton rows={3} />
      ) : !conn.data?.supported ? (
        <Hint>This server does not combine probe results yet. Open a node's Networks tab to run and see its own checks.</Hint>
      ) : view === "nodes" ? (
        <ConnectivityMatrix nodes={nodes} links={conn.data.links} />
      ) : nodes.length < 2 ? (
        <p className="sm muted">Connectivity needs at least two nodes.</p>
      ) : (
        <GroupMatrix groups={groups} links={conn.data.links} />
      )}
    </Card>
  );
}

/** The environments that target this cluster and the network their services join. */
export function EnvironmentNetworks({ cluster, services }: { cluster: Cluster; services: Service[] }) {
  const envsQ = useAllEnvironments();
  const projects = useProjects().data ?? [];
  const fabric = useClusterFabric(cluster.id);
  const envs = (envsQ.data ?? []).filter((e) => e.cluster_id === cluster.id);
  const swarm = cluster.mode === "swarm";
  const hasFabric = !!fabric.data?.spec;
  const network = swarm ? "one overlay per stack" : hasFabric ? meshNetworkName(cluster.id) : "—";
  const driver = swarm ? "overlay" : hasFabric ? "bridge + mesh routes" : "bridge (per node)";

  return (
    <Card title="Environment networks" icon={<span className="hd-ic"><Network className="i" /></span>} aside={hasFabric || swarm || fabric.isLoading ? undefined : <span className="xs faint">No cluster network yet</span>} flush>
      {envsQ.error ? (
        <div className="bd">
          <ErrorNote error={envsQ.error} />
        </div>
      ) : envsQ.isLoading ? (
        <div className="bd">
          <Skeleton rows={2} />
        </div>
      ) : !envs.length ? (
        <p className="sm muted" style={{ padding: "12px 16px" }}>
          No environment targets this cluster yet. <Link to="/projects">Open Projects</Link> to add one.
        </p>
      ) : (
        <div className="tscroll">
          <table className="t">
            <thead>
              <tr>
                <th>Network</th>
                <th>Environment</th>
                <th>Driver</th>
                <th style={{ textAlign: "right" }}>Services</th>
              </tr>
            </thead>
            <tbody>
              {envs.map((e) => {
                const p = projects.find((x) => x.id === e.project_id);
                return (
                  <tr key={e.id}>
                    <td data-label="Network" className="mono sm trunc" title={network}>
                      {network}
                    </td>
                    <td data-label="Environment">
                      <span className="row" style={{ gap: 4, minWidth: 0 }}>
                        {p && <span className="muted trunc">{p.name} /</span>}
                        <EnvLink env={e} />
                      </span>
                    </td>
                    <td data-label="Driver" className="sm">
                      {driver}
                    </td>
                    <td data-label="Services" className="mono" style={{ textAlign: "right" }}>
                      {services.filter((s) => s.environment_id === e.id).length || <span className="faint">—</span>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </Card>
  );
}
