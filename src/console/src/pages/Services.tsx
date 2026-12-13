// Services (design/plans/mockups/services.html): every workload, nested
// Project › Environment, with one KPI per kind.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { Boxes, Box, Layers, Plus, Workflow, X } from "lucide-react";

import { useWorkloads } from "../api/explorer";
import { useCrumbs } from "../app/crumbs";
import { FEmpty, Kpi, PageHead } from "../components/ui/forge";
import { ServicesTable, svcStatus } from "../components/workloads/bits";

const KPIS = [
  { runtime: "container", label: "Containers", icon: <Box className="i" /> },
  { runtime: "compose-service", label: "Compose services", icon: <Layers className="i" /> },
  { runtime: "systemd", label: "Linux daemons", icon: <Workflow className="i" /> },
] as const;

/**
 * Every service across all projects and environments. `/services?cluster=&project=&env=`
 * (links from cluster and node pages) narrows the list; the chip above the table clears it.
 */
export function Services() {
  const search = useSearch({ from: "/services" });
  const navigate = useNavigate();
  const w = useWorkloads();
  useCrumbs([{ label: "Services" }]);
  const { cluster, project, env } = search;
  const rows = w.rows.filter((r) => (!cluster || r.env.clusterId === cluster) && (!project || r.project.id === project) && (!env || r.env.id === env));
  const scope = [cluster && `cluster ${w.clusterOf(cluster)?.name ?? cluster.slice(0, 8)}`, project && `project ${w.tree.find((p) => p.id === project)?.name ?? project.slice(0, 8)}`, env && `environment ${w.environments.find((e) => e.id === env)?.name ?? env.slice(0, 8)}`].filter(Boolean);
  const newHref = { environment: env, cluster };

  return (
    <>
      <PageHead
        title="Services"
        sub="Every workload, nested by project and environment."
        info={<p>A <b>service</b> is one part of a project in one environment: a container, a compose service or a Linux daemon (systemd, its own user). Open one to deploy, scale or configure it.</p>}
        actions={
          <Link to="/services/new" search={newHref} className="btn pri">
            <Plus className="i" />
            New service
          </Link>
        }
      />
      <div className="grid g3 mb">
        {KPIS.map((k) => {
          const of = w.rows.filter((r) => r.s.runtime === k.runtime);
          const down = of.filter((r) => svcStatus(r.s) !== "running").length;
          return <Kpi key={k.runtime} label={k.label} value={w.isLoading ? "—" : of.length} sub={of.length ? `${down} not running` : "none yet"} icon={k.icon} tone={of.some((r) => svcStatus(r.s) === "failed") ? "bad" : undefined} />;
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
        storageKey="services"
        loading={w.isLoading}
        error={w.error}
        empty={
          <FEmpty icon={<Boxes className="i" />} title="No services yet" action={<Link to="/services/new" search={newHref} className="btn sm pri">New service</Link>}>
            A service is one part of a project in one environment: an API in a container or a daemon under systemd.
          </FEmpty>
        }
        actions={
          <Link to="/services/new" search={newHref} className="btn pri sm">
            <Plus className="i" />
            <span className="hide-phone">New service</span>
          </Link>
        }
      />
    </>
  );
}
