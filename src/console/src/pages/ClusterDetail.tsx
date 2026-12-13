// Redesign page (design/plans/mockups/cluster.html): one cluster — topology,
// nodes, services, networking, containers, Swarm, migration and settings.
// Node groups, scheduling defaults and per-group capacity are not built.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { Activity, ArrowRightLeft, Box, Container, Cpu, MapPin, MemoryStick, Network, Plus, Server, Settings, Share2, Waypoints } from "lucide-react";
import { useState } from "react";

import { useClusters, useLatestMetrics, useOnboardingNodes, useServers, useServices } from "../api/hooks";
import { useFleetConnectivity } from "../api/infra";
import { useCrumbs } from "../app/crumbs";
import type { ClusterTab, SwarmSection } from "../app/router";
import { ClusterContainersTab } from "../components/cluster/ClusterContainersTab";
import { ClusterNetworkTab } from "../components/cluster/ClusterNetworkTab";
import { ClusterSettings } from "../components/cluster/ClusterSettings";
import { ClusterSwarmTab } from "../components/cluster/ClusterSwarmTab";
import { ClusterNodes, ClusterServices, ClusterTopology } from "../components/cluster/ClusterViews";
import { Boundary } from "../components/Boundary";
import { ConnectivityMatrix } from "../components/infra/ConnectivityMatrix";
import { ModeBadge, schedulerOf } from "../components/infra/parts";
import { PinToggle } from "../components/Pins";
import { ConvertDialog } from "../components/swarm/ConvertDialog";
import { ErrorNote, Skeleton, bytes } from "../components/ui";
import { Card, FEmpty, Hint, Kpi, PageHead, TabBar, type TabDef } from "../components/ui/forge";
import { ModeGuide } from "./Clusters";

type Tab = Exclude<ClusterTab, "overview">;

/** One cluster. */
export function ClusterDetail() {
  const { clusterId } = useParams({ strict: false }) as { clusterId: string };
  const navigate = useNavigate();
  const { tab: rawTab, section = "overview" } = useSearch({ from: "/clusters/$clusterId" });
  const clustersQ = useClusters();
  const cluster = (clustersQ.data ?? []).find((c) => c.id === clusterId);
  useCrumbs([{ label: "Clusters", to: "/clusters" }, { label: cluster?.name ?? "Cluster" }]);
  const servicesQ = useServices(undefined, clusterId);
  const metrics = useLatestMetrics().data;
  const allNodes = useServers().data ?? [];
  const joining = (useOnboardingNodes().data ?? []).filter((o) => o.cluster_id === clusterId && o.active);
  const conn = useFleetConnectivity(clusterId);
  const [converting, setConverting] = useState(false);

  if (clustersQ.error) return <ErrorNote error={clustersQ.error} />;
  if (clustersQ.isLoading) return <Skeleton rows={6} />;
  if (!cluster)
    return (
      <Card>
        <FEmpty icon={<Server className="i" />} title="Cluster not found" action={<Link to="/clusters" className="btn sm">All clusters</Link>}>
          It may have been deleted.
        </FEmpty>
      </Card>
    );

  const swarm = cluster.mode === "swarm";
  const tab: Tab = rawTab === "overview" || !rawTab || (rawTab === "swarm" && !swarm) ? "topology" : rawTab;
  const setTab = (t: Tab) => void navigate({ to: "/clusters/$clusterId", params: { clusterId }, search: { tab: t === "topology" ? undefined : t }, replace: true });
  const setSection = (sec: SwarmSection) => void navigate({ to: "/clusters/$clusterId", params: { clusterId }, search: { tab: "swarm", section: sec === "overview" ? undefined : sec }, replace: true });

  // The control-plane node takes part in every cluster: list it with the members.
  const nodes = allNodes.filter((n) => n.cluster_id === clusterId || (n.role === "control" && n.status !== "revoked"));
  const unassigned = allNodes.filter((n) => !n.cluster_id && n.role !== "control" && n.status !== "revoked");
  const services = servicesQ.data ?? [];
  const online = nodes.filter((n) => n.status === "online");
  const live = online.map((n) => (metrics && typeof metrics === "object" ? metrics[n.id] : undefined)).filter((m) => m !== undefined);
  const avgCpu = live.length ? live.reduce((a, m) => a + m.cpu, 0) / live.length : undefined;
  const memUsed = live.reduce((a, m) => a + m.mem_used, 0);
  const memTotal = live.reduce((a, m) => a + m.mem_total, 0);
  const cores = live.reduce((a, m) => a + (m.cpus || 0), 0);
  const envCount = cluster.environment_count;

  const tabs: TabDef<Tab>[] = [
    { id: "topology", label: "Topology", icon: <Share2 className="i" /> },
    { id: "nodes", label: "Nodes", icon: <Server className="i" />, count: nodes.length },
    { id: "services", label: "Services", icon: <Box className="i" />, count: servicesQ.data ? services.length : undefined },
    { id: "network", label: "Networking", icon: <Network className="i" /> },
    { id: "containers", label: "Containers", icon: <Container className="i" /> },
    ...(swarm ? [{ id: "swarm" as const, label: "Swarm", icon: <Container className="i" /> }] : []),
    { id: "migrate", label: "Migrate", icon: <ArrowRightLeft className="i" /> },
    { id: "settings", label: "Settings", icon: <Settings className="i" /> },
  ];

  return (
    <>
      <PageHead
        title={
          <span className="row wrap" style={{ gap: 8 }}>
            <span className="trunc" title={cluster.name}>
              {cluster.name}
            </span>
            <ModeBadge mode={cluster.mode} />
          </span>
        }
        info={<ModeGuide />}
        sub={
          <span className="row wrap" style={{ gap: 6 }}>
            <span className="trunc" title={cluster.description || undefined}>
              {cluster.description || "No description"}
            </span>
            <span>· {schedulerOf(cluster.mode)}</span>
            {cluster.region && (
              <span className="row" style={{ gap: 3 }}>
                · <MapPin className="i" />
                {cluster.region}
              </span>
            )}
          </span>
        }
        actions={
          <>
            <PinToggle kind="cluster" id={cluster.id} label={cluster.name} />
            <Link to="/ingress" search={{ cluster: cluster.id }} className="btn">
              <Waypoints className="i" />
              Ingress
            </Link>
            <button type="button" className="btn pri" onClick={() => void navigate({ href: `/nodes/add?cluster=${encodeURIComponent(cluster.id)}` })}>
              <Plus className="i" />
              Add node
            </button>
          </>
        }
      />
      <div className="grid g4 mb">
        <Kpi
          label="Nodes"
          icon={<Server className="i" />}
          value={`${online.length}/${nodes.length}`}
          sub={`online · 1 control plane${joining.length ? ` · ${joining.length} joining` : ""}`}
          tone={nodes.length && online.length < nodes.length ? "warn" : undefined}
          onClick={() => setTab("nodes")}
        />
        <Kpi label="CPU" icon={<Cpu className="i" />} value={avgCpu === undefined ? "—" : `${Math.round(avgCpu)}%`} sub={cores ? `average of ${cores} cores` : "average across online nodes"} />
        <Kpi label="Memory" icon={<MemoryStick className="i" />} value={memTotal ? `${Math.round((memUsed / memTotal) * 100)}%` : "—"} sub={memTotal ? `${bytes(memUsed)} of ${bytes(memTotal)}` : "no samples yet"} />
        <Kpi
          label="Services"
          icon={<Activity className="i" />}
          value={servicesQ.data ? services.length : (cluster.service_count ?? "—")}
          sub={envCount !== undefined ? `${envCount} environment${envCount === 1 ? "" : "s"}` : undefined}
          onClick={() => setTab("services")}
        />
      </div>

      <TabBar tabs={tabs} value={tab} onChange={setTab} label="Cluster sections" />
      <div className="mt">
        {tab === "topology" && (
          <Boundary label="the topology">
            {servicesQ.error && <ErrorNote error={servicesQ.error} />}
            <ClusterTopology nodes={nodes} services={services} />
          </Boundary>
        )}
        {tab === "nodes" && (
          <Boundary label="the nodes tab">
            <ClusterNodes cluster={cluster} nodes={nodes} unassigned={unassigned} services={services} />
          </Boundary>
        )}
        {tab === "services" && (
          <Boundary label="the services tab">
            <ClusterServices services={services} nodes={nodes} loading={servicesQ.isLoading} error={servicesQ.error} />
          </Boundary>
        )}
        {tab === "network" && (
          <Boundary label="the networking tab">
            <div className="col">
              <Card title="Node connectivity" icon={<span className="hd-ic"><Waypoints className="i" /></span>} aside={<span className="xs faint">Latest probe from each node</span>}>
                {conn.error ? (
                  <ErrorNote error={conn.error} />
                ) : conn.isLoading ? (
                  <Skeleton rows={3} />
                ) : !conn.data?.supported ? (
                  <Hint>This server does not combine probe results yet. Open a node's Networks tab to run and see its own checks.</Hint>
                ) : (
                  <ConnectivityMatrix nodes={nodes} links={conn.data.links} />
                )}
              </Card>
              <ClusterNetworkTab clusterId={clusterId} />
            </div>
          </Boundary>
        )}
        {tab === "containers" && (
          <Boundary label="the containers tab">
            <ClusterContainersTab clusterId={clusterId} />
          </Boundary>
        )}
        {tab === "swarm" && swarm && (
          <Boundary label="the Swarm tab">
            <ClusterSwarmTab clusterId={clusterId} environmentId={cluster.environment_id} section={section} onSection={setSection} />
          </Boundary>
        )}
        {tab === "migrate" &&
          (swarm ? (
            <Card title="Migration">
              <Hint tone="bad">This cluster runs Swarm. Converting it back to native is not supported. To move workloads to a native cluster, create one and move each environment to it.</Hint>
              <div className="row mt">
                <Link to="/clusters/new" className="btn">
                  <Plus className="i" />
                  New native cluster
                </Link>
              </div>
            </Card>
          ) : (
            <Card title="Convert to Swarm">
              <Hint tone="warn">
                Native → Swarm changes the cluster's mode. Forge checks the cluster first and converts only when every check passes. <b>It cannot be converted back.</b>
              </Hint>
              <ol className="sm" style={{ paddingLeft: 18 }}>
                <li>The cluster's mode becomes Swarm and a Swarm tab appears.</li>
                <li>No swarm is created yet: create it from the Swarm tab by picking the first manager on one of the {nodes.length} nodes.</li>
                <li>Existing services are not re-created; new stacks in its {envCount ?? "—"} environment{envCount === 1 ? "" : "s"} deploy to the swarm.</li>
                <li>Daemons and Windows services stay on the Forge scheduler.</li>
              </ol>
              <button type="button" className="btn pri" onClick={() => setConverting(true)}>
                <ArrowRightLeft className="i" />
                Check and convert…
              </button>
            </Card>
          ))}
        {tab === "settings" && (
          <Boundary label="the settings tab">
            <ClusterSettings key={cluster.id} cluster={cluster} />
          </Boundary>
        )}
      </div>
      {converting && <ConvertDialog clusterId={cluster.id} clusterName={cluster.name} to="swarm" onClose={() => setConverting(false)} />}
    </>
  );
}
