// Overview: what needs someone now, what is running and where, how full the
// fleet is, what changed, and quick ways into the work.
import { Link } from "@tanstack/react-router";
import { Bell, Box, LayoutGrid, Loader2, Network, Plus, Rocket, Server } from "lucide-react";
import { useMemo } from "react";

import { useAlarmStats, useAlarms } from "../api/alerts";
import { useWorkloads } from "../api/explorer";
import { useClusters, useLatestMetrics, useMe, useProjects, useServers, useServices } from "../api/hooks";
import { useCertificates, useSites } from "../api/ingress";
import { type MetricsHistory, useMetricsHistory } from "../api/metrics";
import { type Cluster, type Server as Node, nodeName } from "../api/types";
import { type DeployBucket, feedDeployActive, useDeploymentFeed, useDeploymentStats } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import { RecentDeployments } from "../components/deploy/RecentDeployments";
import { MiniArea, MiniBars, type MiniPoint, SegBar, dayLabel, hourLabel } from "../components/charts/Mini";
import { usageOf } from "../components/infra/parts";
import { AlertsWeek } from "../components/overview/AlertsWeek";
import { AttentionCard } from "../components/overview/AttentionCard";
import { FleetCard } from "../components/overview/FleetCard";
import { QuickStart } from "../components/overview/QuickStart";
import { ServiceMap } from "../components/overview/ServiceMap";
import { Skeleton } from "../components/ui";
import { PackageUpdatesCard } from "../components/updates/PackageUpdatesCard";
import { Card, FEmpty, Hint, Kpi, PageHead, Pill } from "../components/ui/forge";
import { siteCertificates } from "../lib/certificates";
import { attention, countStates } from "../lib/overview";
import { shortId } from "../lib/shortId";

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

/** Start of the current hour: a stable `since` for queries that key on it. */
const hourStart = () => Math.floor(Date.now() / HOUR) * HOUR;

function greeting(): string {
  const h = new Date().getHours();
  return h < 5 ? "Good evening" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
}

/** Points of a metrics series; null where no node reported. */
const metricPoints = (h: MetricsHistory | undefined, key: "cpu_pct" | "mem_pct"): MiniPoint[] => (h?.points ?? []).map((p) => ({ v: p[key] === null ? null : Math.round(p[key] ?? 0), label: hourLabel(p.t) }));

/** Caption of a chart that has no data: names why. */
function metricNote(q: { isError: boolean; data?: MetricsHistory }, name: string): string {
  if (q.isError) return `${name} unavailable`;
  if (q.data && !q.data.available) return `${name} · needs a newer server`;
  return `${name} · 24h`;
}

export function Overview() {
  useCrumbs([{ label: "Overview" }]);
  const me = useMe();
  const services = useServices();
  const servers = useServers();
  const clusters = useClusters();
  const projects = useProjects();
  const alarms = useAlarms(true);
  const since = hourStart() - 23 * HOUR;
  const fleet = useMetricsHistory({ spanMs: DAY, bucketMs: HOUR });
  const stats = useDeploymentStats({ since, bucket: "hour" });
  // What runs now.
  const recent = useDeploymentFeed({ since: since - 6 * DAY, limit: 6 });
  const inProgress = (Array.isArray(recent.data) ? recent.data : []).filter(feedDeployActive).length;
  const alarmStats = useAlarmStats(7 * DAY);

  const nodes = useMemo(() => (Array.isArray(servers.data) ? servers.data : []), [servers.data]);
  const work = useWorkloads();
  const latest = useLatestMetrics().data;
  const certificates = useCertificates().data;
  const sites = useSites().data;
  const svcList = Array.isArray(services.data) ? services.data : [];
  const states = useMemo(() => countStates(work.tree), [work.tree]);
  const needs = useMemo(() => {
    const disk = new Map(Object.entries(latest && typeof latest === "object" ? latest : {}).flatMap(([id, m]) => ((d) => (d === undefined ? [] : [[id, d] as const]))(usageOf(m).disk)));
    const host = (id: string) => ((n) => (n ? nodeName(n) : shortId(id)))(nodes.find((n) => n.id === id));
    return attention({ alarms: alarms.data ?? [], nodes, tree: work.tree, certificates: Array.isArray(certificates) ? certificates : [], siteCertificates: siteCertificates(sites ?? [], host), disk });
  }, [alarms.data, nodes, work.tree, certificates, sites, latest]);
  const online = nodes.filter((n) => n.status === "online").length;
  const offline = nodes.filter((n) => n.status === "offline").length;
  const open = (Array.isArray(alarms.data) ? alarms.data : []).filter((a) => a.state === "firing");
  const critical = open.filter((a) => a.severity === "critical").length;

  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  const buckets: DeployBucket[] = Array.isArray(stats.data) ? stats.data : [];
  const today = buckets.filter((b) => b.t >= midnight.getTime());
  const sum = (k: keyof DeployBucket, l: DeployBucket[]) => l.reduce((a, b) => a + b[k], 0);
  const deployBars: MiniPoint[] = buckets.slice(-12).map((b) => ({
    v: b.total,
    label: hourLabel(b.t),
    color: b.failed ? "bad" : b.rolled_back ? "warn" : "acc",
    note: [b.failed && `${b.failed} failed`, b.rolled_back && `${b.rolled_back} rolled back`].filter(Boolean).join(" · ") || undefined,
  }));
  const alarmBars: MiniPoint[] = (alarmStats.data?.per_day ?? []).slice(-7).map((d, i, l) => ({ v: d.fired, label: dayLabel(d.t), color: i >= l.length - 2 && d.fired ? "bad" : d.fired ? "warn" : "mute" }));

  const name = me.data?.user?.display_name || me.data?.user?.username || "";
  const clusterList = Array.isArray(clusters.data) ? clusters.data : [];
  const projectList = Array.isArray(projects.data) ? projects.data : [];

  return (
    <>
      <PageHead
        title={name ? `${greeting()}, ${name.split(" ")[0]}` : "Overview"}
        sub={
          projects.isSuccess && clusters.isSuccess
            ? `${projectList.length} project${projectList.length === 1 ? "" : "s"} across ${clusterList.length} cluster${clusterList.length === 1 ? "" : "s"}. What changed, and where to start.`
            : "What changed, and where to start."
        }
        actions={
          <>
            <Link className="btn" to="/templates">
              <LayoutGrid className="i" />
              Templates
            </Link>
            <Link className="btn pri" to="/projects/new">
              <Plus className="i" />
              New project
            </Link>
          </>
        }
      />

      <AttentionCard items={needs} ready={!work.isLoading && !servers.isLoading && !alarms.isLoading && !work.error && !servers.isError && !alarms.isError} calm="No open alerts, every node is online and no service is down." />

      <div className="grid g4 mb ov-kpis">
        <Kpi
          icon={<Box className="i" />}
          label="Services"
          value={services.isLoading || services.isError ? "—" : <>{states.ok + states.busy}<span className="faint text-sm">/{svcList.length}</span></>}
          sub={services.isError ? "Services unavailable" : "running"}
          tone={services.isError || states.down ? "bad" : states.degraded ? "warn" : undefined}
          art={
            svcList.length ? (
              <SegBar
                parts={[
                  { v: states.ok + states.busy, color: "ok" as const, label: "Up" },
                  { v: states.degraded, color: "warn" as const, label: "Degraded" },
                  { v: states.down, color: "bad" as const, label: "Down" },
                  { v: states.off + states.unknown, color: "mute" as const, label: "Other" },
                ].filter((p) => p.v > 0)}
              />
            ) : undefined
          }
        />
        <Kpi
          icon={<Server className="i" />}
          label="Nodes"
          value={servers.isLoading || servers.isError ? "—" : <>{online}<span className="faint text-sm">/{nodes.length}</span></>}
          sub={servers.isError ? "Nodes unavailable" : servers.isLoading ? undefined : offline ? `${offline} offline` : nodes.length ? "all online" : "none yet"}
          tone={servers.isError ? "bad" : offline ? "warn" : undefined}
          art={fleet.data?.points.length ? <MiniArea points={metricPoints(fleet.data, "mem_pct")} color="acc2" unit="%" caption="Fleet memory · 24h" max={100} /> : <span className="xs faint">{metricNote(fleet, "Fleet memory")}</span>}
        />
        <Kpi
          icon={<Rocket className="i" />}
          label={<span className="whitespace-nowrap">Deploys today</span>}
          value={stats.isError || stats.isLoading ? "—" : sum("total", today)}
          sub={
            stats.isError ? (
              "Deploy stats unavailable"
            ) : (
              <>
                {inProgress > 0 && (
                  <span className="row" style={{ gap: 4, whiteSpace: "nowrap" }} title="Deploys under way">
                    <Loader2 className="i animate-spin" aria-hidden /> {inProgress} in progress
                  </span>
                )}
                <span title={`${sum("rolled_back", today)} rolled back`}>{sum("failed", today) || "none"} failed</span>
              </>
            )
          }
          art={deployBars.length ? <MiniBars points={deployBars} unit=" deploys" caption="Deploys per hour" /> : undefined}
        />
        <Kpi
          icon={<Bell className="i" />}
          label={<span className="whitespace-nowrap">Open alerts</span>}
          value={alarms.isError ? "—" : open.length}
          sub={alarms.isError ? "Alarms unavailable" : critical ? `${critical} critical` : "none critical"}
          tone={critical ? "bad" : open.length ? "warn" : undefined}
          art={alarmBars.length ? <MiniBars points={alarmBars} unit=" fired" caption="Alarms fired per day" /> : undefined}
        />
      </div>

      <div className="split">
        <div className="col">
          <ServiceMap w={work} />
          <FleetCard nodes={nodes} services={svcList} />
          <Card title="Clusters" icon={<Network className="i" />} aside={<Link className="btn sm" to="/clusters">{clusterList.length > 4 ? `All ${clusterList.length} clusters` : "All clusters"}</Link>}>
            {clusters.isError ? (
              <Hint tone="bad">Clusters could not be loaded.</Hint>
            ) : clusters.isLoading ? (
              <Skeleton rows={2} />
            ) : clusterList.length === 0 ? (
              <FEmpty icon={<Network className="i" />} title="No clusters yet" action={<Link className="btn sm" to="/clusters/new"><Plus className="i" />New cluster</Link>}>
                A cluster groups nodes that share a network and an ingress.
              </FEmpty>
            ) : (
              <div className="grid g2">
                {clusterList.slice(0, 4).map((c) => (
                  <ClusterCard key={c.id} c={c} nodes={servers.isSuccess ? nodes : null} />
                ))}
              </div>
            )}
          </Card>
          <AlertsWeek />
        </div>
        <div className="col">
          <QuickStart />
          <PackageUpdatesCard />
          <RecentDeployments />
        </div>
      </div>
    </>
  );
}

/** One cluster; `nodes` is null while the node list is loading or failed (the count shows —). */
function ClusterCard({ c, nodes }: { c: Cluster; nodes: Node[] | null }) {
  const mine = (nodes ?? []).filter((n) => n.cluster_id === c.id);
  const up = mine.filter((n) => n.status === "online").length;
  const h = useMetricsHistory({ cluster: c.id, spanMs: DAY, bucketMs: HOUR });
  const pts = metricPoints(h.data, "cpu_pct");
  const last = [...pts].reverse().find((p) => p.v !== null)?.v;
  return (
    <Link className="card click" style={{ padding: 12, color: "inherit", textDecoration: "none" }} to="/clusters/$clusterId" params={{ clusterId: c.id }}>
      <div className="row">
        <b className="trunc grow" title={c.name}>
          {c.name}
        </b>
        <Pill tone={c.mode === "swarm" ? "vio" : "acc"}>{c.mode === "swarm" ? "Swarm" : "Native"}</Pill>
      </div>
      {pts.length > 1 ? <MiniArea points={pts} unit="%" caption="CPU · 24h" max={100} /> : <div className="xs faint mt">{h.isError ? "CPU history unavailable" : "No CPU history yet"}</div>}
      <div className="sm muted">
        {nodes ? `${up}/${mine.length}` : "—"} nodes online · CPU {typeof last === "number" && Number.isFinite(last) ? `${Math.round(last)}%` : "—"}
      </div>
    </Link>
  );
}
