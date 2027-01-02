// Services (design/plans/mockups/services.html): every workload, nested
// Project › Environment, with one KPI per kind.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { Boxes, Box, Layers, Plus, Workflow, X } from "lucide-react";
import { useMemo } from "react";

import { useWorkloads } from "../api/explorer";
import { useDeploymentFeed, type FeedDeployment } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import { MiniBars, hourLabel, type MiniPoint } from "../components/charts/Mini";
import { FEmpty, Kpi, PageHead } from "../components/ui/forge";
import { ServicesTable } from "../components/workloads/bits";
import { isFine, svcStatus } from "../components/workloads/status";
import { serviceState } from "../lib/overview";
import { shortId } from "../lib/shortId";

// The kinds the server runs (ServiceRuntime). The mockup's fourth KPI,
// Windows service, waits for a Windows runtime on the server.
const KPIS = [
  { runtime: "container", label: "Container", icon: <Box className="i" /> },
  { runtime: "compose-service", label: "Compose stack", icon: <Layers className="i" /> },
  { runtime: "systemd", label: "Linux daemon", icon: <Workflow className="i" /> },
] as const;

const HOUR = 3_600_000;
/** KPI chart: 12 two-hour buckets over the last 24 hours. */
const BUCKET = 2 * HOUR;
const BUCKETS = 12;
/** The feed's own maximum page; the Deployed column and the KPI charts read one page. */
const FEED_LIMIT = 200;

/** Deploys of one kind per two hours over the last 24 h; failed buckets in red. */
function deployBars(feed: FeedDeployment[], ids: ReadonlySet<string>, now: number): MiniPoint[] {
  const start = now - BUCKETS * BUCKET;
  const bars = Array.from({ length: BUCKETS }, (_, i) => ({ total: 0, failed: 0, t: start + i * BUCKET }));
  for (const d of feed) {
    if (!ids.has(d.service_id) || d.created_at < start) continue;
    const b = bars[Math.min(BUCKETS - 1, Math.floor((d.created_at - start) / BUCKET))];
    if (!b) continue;
    b.total += 1;
    if (["failed", "aborted"].includes(d.status)) b.failed += 1;
  }
  return bars.map((b) => ({ v: b.total, label: hourLabel(b.t), color: b.failed ? "bad" : b.total ? "acc" : "mute", note: b.failed ? `${b.failed} failed` : undefined }));
}

/**
 * Every service across all projects and environments. `/services?cluster=&project=&env=`
 * (links from cluster and node pages) narrows the list; the chip above the table clears it.
 */
export function Services() {
  const search = useSearch({ from: "/services" });
  const navigate = useNavigate();
  const w = useWorkloads();
  const feed = useDeploymentFeed({ limit: FEED_LIMIT });
  useCrumbs([{ label: "Services" }]);
  const { cluster, project, env } = search;
  const rows = w.rows.filter((r) => (!cluster || r.env.clusterId === cluster) && (!project || r.project.id === project) && (!env || r.env.id === env));
  const scope = [cluster && `cluster ${w.clusterOf(cluster)?.name ?? shortId(cluster)}`, project && `project ${w.tree.find((p) => p.id === project)?.name ?? shortId(project)}`, env && `environment ${w.environments.find((e) => e.id === env)?.name ?? shortId(env)}`].filter(Boolean);
  const newHref = { environment: env, cluster };

  // The feed is newest first, so the first row per service is its latest deploy.
  const deployed = useMemo(() => {
    const latest = new Map<string, FeedDeployment>();
    for (const d of feed.data ?? []) if (d.service_id && !latest.has(d.service_id)) latest.set(d.service_id, d);
    return { latest, error: feed.isError };
  }, [feed.data, feed.isError]);
  const now = feed.dataUpdatedAt || 0;

  return (
    <>
      <PageHead
        title="Services"
        sub="Every workload, nested by project and environment."
        info={
          <p>
            A <b>project</b> is your application. It has <b>environments</b> (production, staging), and each environment targets one cluster. An environment holds <b>services</b>: containers, compose services or Linux daemons (systemd, each under its own user). Open one to deploy, scale or configure it.
          </p>
        }
      />
      <div className="grid g3 mb">
        {KPIS.map((k) => {
          const of = w.rows.filter((r) => r.s.runtime === k.runtime);
          const down = of.filter((r) => !isFine(svcStatus(r.s))).length;
          const bars = feed.data && now ? deployBars(feed.data, new Set(of.map((r) => r.s.id)), now) : [];
          return (
            <Kpi
              key={k.runtime}
              label={k.label}
              value={w.isLoading || w.error ? "—" : of.length}
              sub={w.error ? "Services unavailable" : of.length ? `${down} not running` : "none yet"}
              icon={k.icon}
              tone={of.some((r) => serviceState(r.s) === "down") ? "bad" : undefined}
              art={
                !of.length ? undefined : feed.isError ? (
                  <span className="xs faint">Deploy history unavailable</span>
                ) : bars.some((b) => b.v) ? (
                  <MiniBars points={bars} unit=" deploys" caption={`${k.label} deploys · 24h`} />
                ) : feed.data ? (
                  <span className="xs faint">No deploys · 24h</span>
                ) : undefined
              }
            />
          );
        })}
      </div>
      {scope.length > 0 && (
        <div className="tokens mb" style={{ padding: 0, border: 0 }}>
          <span className="tok">
            <span className="faint">Only</span> {scope.join(" · ")}
            <button type="button" aria-label="Show all services" onClick={() => void navigate({ to: "/services", search: {}, replace: true })}>
              <X className="i" />
            </button>
          </span>
        </div>
      )}
      <ServicesTable
        rows={rows}
        showEnv
        deployed={deployed}
        storageKey="services-list"
        loading={w.isLoading}
        error={w.error}
        empty={
          <FEmpty icon={<Boxes className="i" />} title="No services yet" action={<Link to="/services/new" search={newHref} className="btn sm pri">New service</Link>}>
            A service is one part of a project in one environment: an API in a container or a daemon under systemd.
          </FEmpty>
        }
        actions={
          <Link to="/services/new" search={newHref} className="btn pri sm" title="New service">
            <Plus className="i" />
            <span className="hide-phone">New service</span>
          </Link>
        }
      />
    </>
  );
}
