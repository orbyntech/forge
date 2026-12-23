// Overview (design/plans/mockups/index.html): what is running, what changed,
// and quick ways into the work. No problem list: problems live on Alerts and
// on each object's page.
import { Link } from "@tanstack/react-router";
import { Bell, Box, Container, FolderKanban, LayoutGrid, Loader2, Network, Plus, Rocket, Server, Workflow, Zap } from "lucide-react";
import { useMemo, useState } from "react";

import { useAlarmStats, useAlarms } from "../api/alerts";
import { useClusters, useJobs, useMe, useProjects, useServers, useServices } from "../api/hooks";
import { type MetricsHistory, useMetricsHistory } from "../api/metrics";
import type { Cluster, Job, Project, Server as Node, Service } from "../api/types";
import { type DeployBucket, DEPLOY_SOURCE_LABEL, type FeedDeployment, feedDeployActive, projectColor, useDeploymentFeed, useDeploymentStats } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import { FeedDeploymentDrawer } from "../components/deploy/FeedDeploymentDrawer";
import { liveState } from "../components/InstanceState";
import { PrincipalName } from "../components/PrincipalName";
import { MiniArea, MiniBars, type MiniPoint, dayLabel, hourLabel } from "../components/charts/Mini";
import { jobAction, useJobNames } from "../components/jobMeta";
import { Skeleton, ago, time } from "../components/ui";
import { Card, FEmpty, Hint, Kpi, PageHead, Pill, StatusBadge } from "../components/ui/forge";

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

/** Start of the current hour: a stable `since` for queries that key on it. */
const hourStart = () => Math.floor(Date.now() / HOUR) * HOUR;

function greeting(): string {
  const h = new Date().getHours();
  return h < 5 ? "Good evening" : h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
}

/** A service is running when at least one active placement runs. */
function serviceRunning(s: Service, nodes: Map<string, Node>): boolean {
  return (Array.isArray(s.instances) ? s.instances : []).some((i) => i.role !== "standby" && liveState(i, nodes.get(i.server_id)).kind === "running");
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
  // The same query as Recent deployments (one request): what runs now.
  const recent = useDeploymentFeed({ since: since - 6 * DAY, limit: 6 });
  const inProgress = (Array.isArray(recent.data) ? recent.data : []).filter(feedDeployActive).length;
  const alarmStats = useAlarmStats(7 * DAY);

  const nodes = useMemo(() => (Array.isArray(servers.data) ? servers.data : []), [servers.data]);
  const nodeMap = useMemo(() => new Map(nodes.map((n) => [n.id, n])), [nodes]);
  const svcList = Array.isArray(services.data) ? services.data : [];
  const running = svcList.filter((s) => serviceRunning(s, nodeMap)).length;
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

      <div className="grid g4 mb">
        <Kpi
          icon={<Box className="i" />}
          label="Services"
          value={services.isLoading || services.isError ? "—" : <>{running}<span className="faint text-sm">/{svcList.length}</span></>}
          sub={services.isError ? "Services unavailable" : "running"}
          tone={services.isError ? "bad" : undefined}
          art={fleet.data?.points.length ? <MiniArea points={metricPoints(fleet.data, "cpu_pct")} unit="%" caption="Fleet CPU · 24h" max={100} /> : <span className="xs faint">{metricNote(fleet, "Fleet CPU")}</span>}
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
          label="Deploys today"
          value={stats.isError || stats.isLoading ? "—" : sum("total", today)}
          sub={
            stats.isError ? (
              "Deploy stats unavailable"
            ) : (
              <>
                {inProgress > 0 && (
                  <span className="row" style={{ display: "inline-flex", gap: 4 }} title="Deploys under way">
                    <Loader2 className="i animate-spin" aria-hidden /> {inProgress} in progress ·{" "}
                  </span>
                )}
                {[`${sum("failed", today)} failed`, `${sum("rolled_back", today)} rolled back`].join(" · ")}
              </>
            )
          }
          art={deployBars.length ? <MiniBars points={deployBars} unit=" deploys" caption="Deploys per hour" /> : undefined}
        />
        <Kpi
          icon={<Bell className="i" />}
          label="Open alerts"
          value={alarms.isError ? "—" : open.length}
          sub={alarms.isError ? "Alarms unavailable" : critical ? `${critical} critical` : "none critical"}
          tone={critical ? "bad" : open.length ? "warn" : undefined}
          art={alarmBars.length ? <MiniBars points={alarmBars} unit=" fired" caption="Alarms fired per day" /> : undefined}
        />
      </div>

      <div className="split">
        <div className="col">
          <Card title="Projects" icon={<FolderKanban className="i" />} aside={<Link className="btn sm" to="/projects">All projects</Link>}>
            {projects.isError ? (
              <Hint tone="bad">Projects could not be loaded.</Hint>
            ) : projects.isLoading ? (
              <Skeleton rows={2} />
            ) : projectList.length === 0 ? (
              <FEmpty icon={<FolderKanban className="i" />} title="Create your first project" action={<Link className="btn pri sm" to="/projects/new"><Plus className="i" />New project</Link>}>
                A project holds environments (production, staging) and their services.
              </FEmpty>
            ) : (
              <div className="grid g2">
                {projectList.map((p) => (
                  <ProjectCard key={p.id} p={p} services={svcList} nodes={nodeMap} />
                ))}
              </div>
            )}
          </Card>
          <Card title="Clusters" icon={<Network className="i" />} aside={<Link className="btn sm" to="/clusters">All clusters</Link>}>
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
                {clusterList.map((c) => (
                  <ClusterCard key={c.id} c={c} nodes={servers.isSuccess ? nodes : null} />
                ))}
              </div>
            )}
          </Card>
        </div>
        <div className="col">
          <RecentDeployments since={since - 6 * DAY} />
          <Card title="Quick start" icon={<Zap className="i" />}>
            <div className="col" style={{ gap: 8 }}>
              <Link className="btn" style={{ justifyContent: "flex-start", height: 40 }} to="/projects/new">
                <FolderKanban className="i" />
                Create a project
              </Link>
              <Link className="btn" style={{ justifyContent: "flex-start", height: 40 }} to="/services/new">
                <Rocket className="i" />
                Deploy a service
              </Link>
              <Link className="btn" style={{ justifyContent: "flex-start", height: 40 }} to="/templates">
                <Container className="i" />
                Start from a template
              </Link>
              <Link className="btn" style={{ justifyContent: "flex-start", height: 40 }} to="/clusters/new">
                <Network className="i" />
                Create a cluster
              </Link>
              <Link className="btn" style={{ justifyContent: "flex-start", height: 40 }} to="/nodes/add">
                <Server className="i" />
                Add a node
              </Link>
            </div>
          </Card>
        </div>
      </div>
    </>
  );
}

function ProjectCard({ p, services, nodes }: { p: Project; services: Service[]; nodes: Map<string, Node> }) {
  const envs = Array.isArray(p.environments) ? p.environments : [];
  const envIds = new Set(envs.map((e) => e.id));
  const mine = services.filter((s) => envIds.has(s.environment_id));
  const down = mine.filter((s) => (s.instances ?? []).length > 0 && !serviceRunning(s, nodes)).length;
  return (
    <Link className="card click" style={{ padding: 14, color: "inherit", textDecoration: "none" }} to="/projects/$projectId" params={{ projectId: p.id }}>
      <div className="row">
        <span className="tile" style={{ ["--c" as string]: projectColor(p) }}>
          {(p.name.trim()[0] ?? "?").toUpperCase()}
        </span>
        <div className="grow" style={{ minWidth: 0 }}>
          <b className="trunc" title={p.name} style={{ display: "block" }}>
            {p.name}
          </b>
          <div className="xs faint">
            {envs.length} environment{envs.length === 1 ? "" : "s"} · {p.service_count ?? mine.length} services
          </div>
        </div>
        {down ? <StatusBadge status="degraded" label={`${down} not running`} /> : mine.length ? <StatusBadge status="healthy" /> : null}
      </div>
      {envs.length > 0 && (
        <div className="row wrap mt" style={{ gap: 4 }}>
          {envs.map((e) => (
            <Pill key={e.id} tone="line">
              {e.name}
            </Pill>
          ))}
        </div>
      )}
    </Link>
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

/** Newest deployments as a timeline; on an older server without the feed, the newest jobs. */
function RecentDeployments({ since }: { since: number }) {
  const feed = useDeploymentFeed({ since, limit: 6 });
  const fallback = feed.isError;
  const jobs = useJobs(fallback);
  const names = useJobNames();
  const rows: FeedDeployment[] = Array.isArray(feed.data) ? feed.data : [];
  const recentJobs: Job[] = (Array.isArray(jobs.data) ? jobs.data : []).slice(0, 6);
  const tone = (s: string) => (s === "succeeded" || s === "success" ? "ok" : s === "failed" || s === "aborted" ? "bad" : s === "rolled_back" ? "warn" : "");
  const [open, setOpen] = useState<FeedDeployment>();
  return (
    <Card title={fallback ? "Recent jobs" : "Recent deployments"} icon={<Rocket className="i" />} aside={<Link className="btn sm" to="/jobs">Jobs</Link>}>
      {fallback ? (
        recentJobs.length === 0 ? (
          <div className="sm muted">Nothing has run yet.</div>
        ) : (
          <div className="timeline">
            {recentJobs.map((j) => (
              <div key={j.id} className={`ev2 ${tone(j.status)}`}>
                <b className="trunc" style={{ display: "block" }} title={jobAction(j, names)}>
                  {jobAction(j, names)}
                </b>
                <div className="sm muted">
                  <span title={time(j.created_at)}>{ago(j.created_at)}</span> · {j.status}
                </div>
              </div>
            ))}
          </div>
        )
      ) : feed.isLoading ? (
        <div className="xs faint">Loading…</div>
      ) : rows.length === 0 ? (
        <div className="sm muted">
          No deployments this week. <Link to="/services/new">Deploy a service</Link>
        </div>
      ) : (
        <div className="timeline">
          {rows.map((d) => (
            <div key={d.id} className={`ev2 ${tone(d.status)}`}>
              <div className="row" style={{ gap: 6, minWidth: 0 }}>
                <button type="button" className="linkbtn trunc" style={{ fontWeight: 600, fontSize: "inherit", textAlign: "left" }} onClick={() => setOpen(d)} title={`Open the deploy of ${d.target_name}`}>
                  {d.stack_id ? `stack ${d.target_name}` : d.target_name}
                </button>
                {d.release && <span className="mono xs faint">r{d.release}</span>}
                <span className="grow" />
                {feedDeployActive(d) && <Loader2 className="i animate-spin" aria-label="In progress" />}
                <StatusBadge status={d.status} />
              </div>
              <div className="sm muted">
                <span title={time(d.created_at)}>{ago(d.created_at)}</span> · {DEPLOY_SOURCE_LABEL[d.source]}
                {d.principal && (
                  <>
                    {" · "}
                    <PrincipalName value={d.principal} />
                  </>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
      {open && <FeedDeploymentDrawer row={rows.find((r) => r.id === open.id) ?? open} onClose={() => setOpen(undefined)} />}
      {fallback && <div className="xs faint mt"><Workflow className="i" /> The deployments feed needs a newer server; showing jobs.</div>}
    </Card>
  );
}
