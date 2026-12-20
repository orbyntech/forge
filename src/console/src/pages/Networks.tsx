// Redesign page (design/plans/mockups/networks.html), built from what exists:
// the interfaces each agent reports, combined node-to-node probe results
// (`GET /connectivity`), and each cluster's forge-mesh network and Swarm
// overlays. Host networks as an entity, the network map and per-network
// probing are not built. DNS keeps its own page at /dns.
import { Link } from "@tanstack/react-router";
import { ArrowRight, Globe, Grid3x3, Link2, Network, TriangleAlert, Waypoints } from "lucide-react";
import { useState } from "react";

import { useClusters, useServers } from "../api/hooks";
import { nodeInterfaces, useFleetConnectivity, type FleetLink, type NodeInterface } from "../api/infra";
import { useSwarmNetworks } from "../api/swarm";
import { nodeName, type Cluster, type Server as Node } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { ConnectivityMatrix } from "../components/infra/ConnectivityMatrix";
import { Latency, ModeBadge, NetChip, NodeLink } from "../components/infra/parts";
import { leaseOf, useClusterFabric } from "../components/IpTag";
import { ErrorNote, Select, Skeleton, ago, time } from "../components/ui";
import { DataTable } from "../components/ui/datatable";
import { Card, FEmpty, Hint, Kpi, PageHead, StatusBadge, TabBar } from "../components/ui/forge";

type Tab = "interfaces" | "links" | "matrix" | "clusters";
interface IfaceRow {
  node: Node;
  iface: NodeInterface;
}

/** Interfaces, connectivity and cluster networks across the fleet. */
export function Networks() {
  useCrumbs([{ label: "Networks" }]);
  const nodesQ = useServers();
  const clusters = useClusters().data ?? [];
  const [cluster, setCluster] = useState("");
  const [tab, setTab] = useState<Tab>("interfaces");
  const conn = useFleetConnectivity(cluster || undefined);

  const nodes = (nodesQ.data ?? []).filter((n) => n.status !== "revoked" && (!cluster || n.cluster_id === cluster || n.role === "control"));
  const ifaces: IfaceRow[] = nodes.flatMap((node) => nodeInterfaces(node).map((iface) => ({ node, iface })));
  const subnets = new Set(ifaces.map((r) => r.iface.cidr).filter(Boolean));
  const links = conn.data?.links ?? [];
  const down = links.filter((l) => !l.ok);
  const lat = links.filter((l) => l.ok && l.latency_ms !== undefined).map((l) => l.latency_ms!);
  const avg = lat.length ? lat.reduce((a, b) => a + b, 0) / lat.length : undefined;
  const nodeById = (id: string) => (nodesQ.data ?? []).find((n) => n.id === id);
  const clusterOf = (n?: Node) => clusters.find((c) => c.id === n?.cluster_id);
  const shownClusters = clusters.filter((c) => !cluster || c.id === cluster);

  return (
    <>
      <PageHead
        title="Networks"
        sub="How nodes connect: the interfaces each agent reports, node-to-node reachability, and each cluster's mesh and overlay networks."
        info={
          <>
            <p>Agents report their IPv4 interfaces when they collect facts. Each node probes its peers (ICMP, or a TCP connect when ping is filtered); this page shows the latest result of every pair.</p>
            <p>
              <b>forge-mesh</b> is the encrypted WireGuard network Forge runs between a cluster's nodes. DNS zones and records are on the <Link to="/dns">DNS</Link> page.
            </p>
          </>
        }
        actions={
          <div style={{ minWidth: 170 }}>
            <Select aria-label="Cluster" value={cluster} onChange={(e) => setCluster(e.target.value)}>
              <option value="">All clusters</option>
              {clusters.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </Select>
          </div>
        }
      />
      <div className="grid g4 mb">
        <Kpi label="Subnets" icon={<Network className="i" />} value={nodesQ.isLoading ? "—" : subnets.size} sub={`${ifaces.length} interface${ifaces.length === 1 ? "" : "s"} on ${new Set(ifaces.map((r) => r.node.id)).size} of ${nodes.length} nodes`} />
        <Kpi label="Links" icon={<Link2 className="i" />} value={conn.data?.supported ? links.length : "—"} sub="node pairs probed" />
        <Kpi label="Links down" icon={<TriangleAlert className="i" />} tone={down.length ? "bad" : undefined} value={conn.data?.supported ? down.length : "—"} sub={down[0] ? `${nodeById(down[0].from) ? nodeName(nodeById(down[0].from)!) : "?"} → ${nodeById(down[0].to) ? nodeName(nodeById(down[0].to)!) : "?"}` : "all reachable"} />
        <Kpi label="Avg latency" icon={<Waypoints className="i" />} value={avg === undefined ? "—" : `${avg < 10 ? avg.toFixed(1) : Math.round(avg)} ms`} sub={lat.length ? `max ${Math.round(Math.max(...lat))} ms` : "no results yet"} />
      </div>

      <TabBar
        tabs={[
          { id: "interfaces", label: "Interfaces", icon: <Network className="i" />, count: ifaces.length },
          { id: "links", label: "Node links", icon: <Link2 className="i" />, count: conn.data?.supported ? links.length : undefined },
          { id: "matrix", label: "Matrix", icon: <Grid3x3 className="i" /> },
          { id: "clusters", label: "Cluster networks", icon: <Globe className="i" />, count: shownClusters.length },
        ]}
        value={tab}
        onChange={setTab}
        label="Network views"
      />
      <div className="mt col">
        {tab === "interfaces" && (
          <DataTable
            rows={ifaces}
            rowKey={(r) => `${r.node.id}:${r.iface.name}:${r.iface.address}`}
            noun="interfaces"
            storageKey="net-interfaces"
            loading={nodesQ.isLoading}
            error={nodesQ.error}
            placeholder="Search node, device or address…"
            text={(r) => `${nodeName(r.node)} ${r.iface.name} ${r.iface.address} ${r.iface.cidr ?? ""}`}
            facets={[
              { label: "Node", get: (r) => nodeName(r.node) },
              { label: "Cluster", get: (r) => clusterOf(r.node)?.name ?? "No cluster" },
            ]}
            groupBy={[
              {
                label: "Network",
                get: (r) => r.iface.cidr ?? "unknown prefix",
                render: (k) => <NetChip label={k} />,
                aside: (_k, rows) => <span className="xs faint">{new Set(rows.map((r) => r.node.id)).size} node(s)</span>,
              },
            ]}
            empty={
              <FEmpty icon={<Network className="i" />} title="No interfaces reported">
                Agents report their interfaces when they collect facts (on connect, then daily).
              </FEmpty>
            }
            columns={[
              { id: "node", header: "Node", sort: (r) => nodeName(r.node), cell: (r) => <NodeLink node={r.node} /> },
              { id: "dev", header: "Device", sort: (r) => r.iface.name, cell: (r) => <span className="mono">{r.iface.name}</span> },
              { id: "addr", header: "Address", sort: (r) => r.iface.address, cell: (r) => <span className="mono">{r.iface.address}{r.iface.prefix !== undefined && <span className="faint">/{r.iface.prefix}</span>}</span> },
              { id: "status", header: "Node status", cell: (r) => <StatusBadge status={r.node.status} /> },
              { id: "cluster", header: "Cluster", cell: (r) => (clusterOf(r.node) ? <Link to="/clusters/$clusterId" params={{ clusterId: clusterOf(r.node)!.id }}>{clusterOf(r.node)!.name}</Link> : <span className="faint">—</span>) },
            ]}
          />
        )}

        {tab === "links" && <LinksTab links={links} nodeById={nodeById} clusterOf={clusterOf} loading={conn.isLoading} error={conn.error} supported={conn.data?.supported !== false} />}

        {tab === "matrix" &&
          (conn.error ? (
            <ErrorNote error={conn.error} />
          ) : conn.isLoading ? (
            <Skeleton rows={4} />
          ) : !conn.data?.supported ? (
            <Unsupported />
          ) : (
            shownClusters.map((c) => (
              <Card key={c.id} title={c.name} aside={<ModeBadge mode={c.mode} />}>
                <ConnectivityMatrix nodes={nodes.filter((n) => n.cluster_id === c.id || n.role === "control")} links={links} />
              </Card>
            ))
          ))}

        {tab === "clusters" &&
          (shownClusters.length ? (
            shownClusters.map((c) => <ClusterNet key={c.id} cluster={c} nodes={nodes.filter((n) => n.cluster_id === c.id)} />)
          ) : (
            <Card>
              <FEmpty title="No clusters" action={<Link to="/clusters/new" className="btn sm pri">New cluster</Link>}>
                Cluster networks belong to clusters.
              </FEmpty>
            </Card>
          ))}
      </div>
    </>
  );
}

function Unsupported() {
  return <Hint>This server does not combine probe results yet. Open a node's Networks tab to run and see its own checks.</Hint>;
}

function LinksTab({ links, nodeById, clusterOf, loading, error, supported }: { links: FleetLink[]; nodeById: (id: string) => Node | undefined; clusterOf: (n?: Node) => Cluster | undefined; loading: boolean; error: unknown; supported: boolean }) {
  if (!supported) return <Unsupported />;
  return (
    <DataTable
      rows={links}
      rowKey={(l) => `${l.from}>${l.to}`}
      noun="links"
      storageKey="net-links"
      loading={loading}
      error={error}
      text={(l) => `${nodeById(l.from) ? nodeName(nodeById(l.from)!) : l.from} ${nodeById(l.to) ? nodeName(nodeById(l.to)!) : l.to}`}
      quick={{ get: (l) => (l.ok ? "up" : "unreachable") }}
      facets={[{ label: "From cluster", get: (l) => clusterOf(nodeById(l.from))?.name ?? "No cluster" }]}
      groupBy={[
        {
          label: "Cluster",
          get: (l) => clusterOf(nodeById(l.from))?.name ?? "No cluster",
          render: (k) => (
            <>
              <Globe className="i" />
              <span className="trunc">{k}</span>
            </>
          ),
          aside: (_k, rows) => (rows.some((l) => !l.ok) ? <StatusBadge status="failed" label={`${rows.filter((l) => !l.ok).length} down`} /> : <StatusBadge status="ok" label="all up" />),
        },
      ]}
      empty={
        <FEmpty icon={<Link2 className="i" />} title="No probe results yet">
          Nodes report reachability to their peers after a check runs. Run one from a node's Networks tab.
        </FEmpty>
      }
      columns={[
        {
          id: "path",
          header: "From → to",
          sort: (l) => nodeById(l.from)?.hostname ?? l.from,
          cell: (l) => (
            <span className="row" style={{ gap: 6 }}>
              <NodeLink node={nodeById(l.from)} id={l.from} />
              <ArrowRight className="i faint" aria-hidden />
              <NodeLink node={nodeById(l.to)} id={l.to} />
            </span>
          ),
        },
        { id: "status", header: "Status", sort: (l) => (l.ok ? 1 : 0), cell: (l) => <StatusBadge status={l.ok ? "up" : "unreachable"} /> },
        { id: "latency", header: "Latency", right: true, sort: (l) => l.latency_ms ?? 1e9, cell: (l) => (l.ok ? <Latency ms={l.latency_ms} /> : <span className="faint">—</span>) },
        { id: "checked", header: "Checked", sort: (l) => -(l.checked_at ?? 0), cell: (l) => (l.checked_at ? <span className="sm muted" title={time(l.checked_at)}>{ago(l.checked_at)}</span> : <span className="faint">—</span>) },
      ]}
    />
  );
}

/** One cluster's forge-mesh plan and, on Swarm, its overlay networks. */
function ClusterNet({ cluster, nodes }: { cluster: Cluster; nodes: Node[] }) {
  const fabric = useClusterFabric(cluster.id);
  const swarm = useSwarmNetworks(cluster.id, cluster.mode === "swarm");
  const spec = fabric.data?.spec;
  const sync = fabric.data?.status?.nodes ?? {};
  return (
    <Card
      title={
        <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }} search={{ tab: "network" }} className="trunc">
          <h2 style={{ display: "inline" }}>{cluster.name}</h2>
        </Link>
      }
      aside={<ModeBadge mode={cluster.mode} />}
      flush
    >
      {fabric.error ? (
        <div style={{ padding: 14 }}>
          <ErrorNote error={fabric.error} />
        </div>
      ) : fabric.isLoading ? (
        <div style={{ padding: 14 }}>
          <Skeleton rows={2} />
        </div>
      ) : !spec ? (
        <div style={{ padding: 14 }}>
          <Hint>
            No cluster network yet. Set it up from the cluster's{" "}
            <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }} search={{ tab: "network" }}>
              Networking tab
            </Link>
            .
          </Hint>
        </div>
      ) : (
        <div className="tscroll">
          <table className="t">
            <thead>
              <tr>
                <th>Network</th>
                <th>Node</th>
                <th>Mesh address</th>
                <th>State</th>
              </tr>
            </thead>
            <tbody>
              {nodes.length === 0 && (
                <tr>
                  <td colSpan={4} className="sm muted">
                    <NetChip label={`forge-mesh · ${spec.subnet}`} /> · {spec.domain} · no nodes yet
                  </td>
                </tr>
              )}
              {nodes.map((n) => (
                <tr key={n.id}>
                  <td data-label="Network">
                    <NetChip label={`forge-mesh · ${spec.subnet}`} title={`Domain ${spec.domain}, UDP ${spec.port}`} />
                  </td>
                  <td data-label="Node">
                    <NodeLink node={n} />
                  </td>
                  <td data-label="Mesh address" className="mono">{leaseOf(fabric.data, "node", n.id) ?? "—"}</td>
                  <td data-label="State">
                    {sync[n.id] ? (
                      <span title={sync[n.id]!.error ?? undefined}>
                        <StatusBadge status={sync[n.id]!.state === "retrying" || sync[n.id]!.state === "waiting" ? "pending" : sync[n.id]!.state} label={sync[n.id]!.state} />
                      </span>
                    ) : (
                      <span className="faint">—</span>
                    )}
                  </td>
                </tr>
              ))}
              {(swarm.data ?? []).map((w) => (
                <tr key={w.id || w.name}>
                  <td data-label="Network">
                    <NetChip label={w.name} />
                  </td>
                  <td data-label="Node" className="sm muted">
                    Swarm {w.driver}
                    {w.ingress ? " · routing mesh" : ""}
                    {w.encrypted ? " · encrypted" : ""}
                  </td>
                  <td data-label="Subnet" className="mono">{w.subnets.join(", ") || "—"}</td>
                  <td data-label="Services" className="sm muted">{w.services.length ? `${w.services.length} service(s)` : "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {swarm.error && cluster.mode === "swarm" && (
        <div style={{ padding: "0 14px 14px" }}>
          <ErrorNote error={swarm.error} />
        </div>
      )}
    </Card>
  );
}
