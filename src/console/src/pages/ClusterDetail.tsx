// Redesign page (design/plans/mockups/cluster.html): one cluster — topology,
// node groups, nodes, services, scheduling, networking, containers, Swarm,
// migration and settings. Node groups are the `group:` node tag (no group
// objects); scheduling defaults are not built, so that tab is read-only.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { Activity, ArrowRightLeft, BarChart3, Box, Container, Cpu, MapPin, MemoryStick, Network, Plus, Server, Settings, Share2, Tag, Waypoints } from "lucide-react";
import { useState } from "react";

import { useClusters, useLatestMetrics, useOnboardingNodes, useServers, useServices } from "../api/hooks";
import { type MetricsHistory, useMetricsHistory } from "../api/metrics";
import { useCrumbs } from "../app/crumbs";
import type { ClusterTab, SwarmSection } from "../app/router";
import { MiniArea, SegBar, hourLabel, type MiniPoint } from "../components/charts/Mini";
import { ClusterConnectivity, EnvironmentNetworks } from "../components/cluster/ClusterConnectivity";
import { ClusterContainersTab } from "../components/cluster/ClusterContainersTab";
import { ClusterGroupsTab, ClusterSchedulingTab } from "../components/cluster/ClusterGroups";
import { ClusterNetworkTab } from "../components/cluster/ClusterNetworkTab";
import { ClusterSettings } from "../components/cluster/ClusterSettings";
import { ClusterSwarmTab } from "../components/cluster/ClusterSwarmTab";
import { ClusterTopology } from "../components/cluster/ClusterTopology";
import { ClusterNodes, ClusterServices } from "../components/cluster/ClusterViews";
import { groupNodes } from "../components/cluster/groups";
import { UpgradeAgents } from "../components/cluster/UpgradeAgents";
import { Boundary } from "../components/Boundary";
import { ModeBadge, schedulerOf } from "../components/infra/parts";
import { PinToggle } from "../components/Pins";
import { liveState } from "../components/InstanceState";
import { ConvertDialog } from "../components/swarm/ConvertDialog";
import { ErrorNote, Skeleton, bytes } from "../components/ui";
import { Card, FEmpty, Hint, Kpi, PageHead, TabBar, type TabDef } from "../components/ui/forge";
import { ModeGuide } from "./Clusters";

type Tab = Exclude<ClusterTab, "overview">;

const DAY = 86_400_000;
const HOUR = 3_600_000;
const points = (h: MetricsHistory | undefined, key: "cpu_pct" | "mem_pct"): MiniPoint[] => (h?.points ?? []).map((p) => ({ v: p[key] === null ? null : Math.round(p[key] ?? 0), label: hourLabel(p.t) }));
/** Why a KPI has no chart. */
const noHistory = (q: { isError: boolean; data?: MetricsHistory }) => (q.isError ? "history unavailable" : q.data && !q.data.available ? "no history on this server" : "no history yet");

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
  const history = useMetricsHistory({ cluster: clusterId, spanMs: DAY, bucketMs: HOUR });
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
  const named = groupNodes(nodes).filter((g) => !g.ungrouped).length;
  const cpuPts = points(history.data, "cpu_pct");
  const memPts = points(history.data, "mem_pct");
  // Services by how their placements run: every one running, some other state, or not placed.
  const svcRun = services.map((s) => {
    const list = Array.isArray(s.instances) ? s.instances : [];
    if (!list.length) return "none";
    return list.every((i) => liveState(i, allNodes.find((n) => n.id === i.server_id)).kind === "running") ? "ok" : "other";
  });

  const tabs: TabDef<Tab>[] = [
    { id: "topology", label: "Topology", icon: <Share2 className="i" /> },
    { id: "groups", label: "Node groups", icon: <Tag className="i" />, count: named },
    { id: "nodes", label: "Nodes", icon: <Server className="i" />, count: nodes.length },
    { id: "services", label: "Services", icon: <Box className="i" />, count: servicesQ.data ? services.length : undefined },
    { id: "scheduling", label: "Scheduling", icon: <BarChart3 className="i" /> },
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
            <button type="button" className="btn" onClick={() => void navigate({ href: `/nodes/add?cluster=${encodeURIComponent(cluster.id)}` })}>
              <Plus className="i" />
              Add node
            </button>
            <UpgradeAgents nodes={nodes} />
          </>
        }
      />
      <div className="grid g4 mb">
        <Kpi
          label="Nodes"
          icon={<Server className="i" />}
          value={nodes.length}
          sub={`${named ? `${named} group${named === 1 ? "" : "s"} · ` : ""}${online.length} online${joining.length ? ` · ${joining.length} joining` : ""}`}
          tone={nodes.length && online.length < nodes.length ? "warn" : undefined}
          art={
            nodes.length ? (
              <div className="kv-dots" role="img" aria-label={`${online.length} of ${nodes.length} nodes online`}>
                {nodes.map((n) => (
                  <i key={n.id} title={`${n.hostname} · ${n.status === "online" && n.drained ? "drained" : n.status}`} style={{ background: n.status === "online" ? (n.drained ? "var(--color-warn)" : "var(--color-ok)") : n.status === "offline" ? "var(--color-bad)" : "var(--color-line-strong)" }} />
                ))}
              </div>
            ) : undefined
          }
          onClick={() => setTab("nodes")}
        />
        <Kpi
          label="CPU"
          icon={<Cpu className="i" />}
          value={avgCpu === undefined ? "—" : `${Math.round(avgCpu)}%`}
          sub={cores ? `${cores} cores` : "average across online nodes"}
          art={cpuPts.length > 1 ? <MiniArea points={cpuPts} unit="%" caption="CPU · 24h" max={100} /> : <span className="xs faint">{noHistory(history)}</span>}
        />
        <Kpi
          label="Memory"
          icon={<MemoryStick className="i" />}
          value={memTotal ? `${Math.round((memUsed / memTotal) * 100)}%` : "—"}
          sub={memTotal ? `${bytes(memUsed)} / ${bytes(memTotal)}` : "no samples yet"}
          art={memPts.length > 1 ? <MiniArea points={memPts} color="acc2" unit="%" caption="Memory · 24h" max={100} /> : <span className="xs faint">{noHistory(history)}</span>}
        />
        <Kpi
          label="Services"
          icon={<Activity className="i" />}
          value={servicesQ.data ? services.length : (cluster.service_count ?? "—")}
          sub={envCount !== undefined ? `${envCount} environment${envCount === 1 ? "" : "s"}` : undefined}
          art={
            services.length ? (
              <SegBar
                parts={[
                  { v: svcRun.filter((x) => x === "ok").length, color: "ok", label: "running" },
                  { v: svcRun.filter((x) => x === "other").length, color: "warn", label: "other" },
                  { v: svcRun.filter((x) => x === "none").length, color: "mute", label: "not placed" },
                ]}
              />
            ) : undefined
          }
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
        {tab === "groups" && (
          <Boundary label="the node groups tab">
            <ClusterGroupsTab nodes={nodes} services={services} />
          </Boundary>
        )}
        {tab === "nodes" && (
          <Boundary label="the nodes tab">
            <ClusterNodes cluster={cluster} nodes={nodes} unassigned={unassigned} services={services} />
          </Boundary>
        )}
        {tab === "services" && (
          <Boundary label="the services tab">
            <ClusterServices clusterId={clusterId} />
          </Boundary>
        )}
        {tab === "scheduling" && (
          <Boundary label="the scheduling tab">
            <ClusterSchedulingTab cluster={cluster} nodes={nodes} services={services} />
          </Boundary>
        )}
        {tab === "network" && (
          <Boundary label="the networking tab">
            <div className="col">
              <ClusterConnectivity clusterId={clusterId} nodes={nodes} />
              <EnvironmentNetworks cluster={cluster} services={services} />
              <div className="row wrap sm muted">
                <span className="grow">Public routes into this cluster (domains, TLS) are set in Ingress.</span>
                <Link to="/ingress" search={{ cluster: cluster.id }} className="btn sm">
                  <Waypoints className="i" />
                  Ingress
                </Link>
              </div>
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
