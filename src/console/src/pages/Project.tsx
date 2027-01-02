// Project (design/plans/mockups/project.html): one application with its
// environments, services and deploy activity. forge.yml, shared variables and
// per-project access are not built yet (ui-replacement.md) and are left out.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { Activity, Box, FolderX, Layers, Pencil, Plus, Rocket, Scale, Trash2 } from "lucide-react";
import { useState } from "react";

import { useWorkloads } from "../api/explorer";
import { useDeploymentFeed, useDeploymentStats } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import type { PROJECT_TABS } from "../app/router";
import { NewEnvironmentDrawer } from "../components/EnvironmentDialogs";
import { PinToggle } from "../components/Pins";
import { DeleteProjectConfirm, ProjectDrawer } from "../components/ProjectDialogs";
import { ErrorNote, Skeleton } from "../components/ui";
import { Card, FEmpty, Hint, Kpi, PageHead, TabBar } from "../components/ui/forge";
import { DeployTimeline, EnvCard, MiniBars, ProjectTile, SegBar, ServicesTable } from "../components/workloads/bits";
import { replicasOf, svcStatus } from "../components/workloads/status";
import { errorText } from "../app/toast";

type Tab = (typeof PROJECT_TABS)[number];
const ENV_COLORS = ["var(--color-accent)", "var(--color-accent-2)", "var(--color-violet)", "var(--color-orange)", "var(--color-teal)", "var(--color-indigo)"];
const DAY = 86_400_000;

/** `/projects/$projectId`; keyed on the id so drawers never carry over. */
export function Project() {
  const { projectId } = useParams({ from: "/projects/$projectId" });
  return <ProjectPage key={projectId} id={projectId} />;
}

function ProjectPage({ id }: { id: string }) {
  const { tab = "environments" } = useSearch({ from: "/projects/$projectId" });
  const navigate = useNavigate();
  const w = useWorkloads();
  const [dialog, setDialog] = useState<"edit" | "env" | "delete" | null>(null);
  // Seven days, rounded to the hour so the query key stays stable across renders.
  const [since] = useState(() => Math.floor((Date.now() - 7 * DAY) / 3_600_000) * 3_600_000);
  const stats = useDeploymentStats({ project: id, since, bucket: "day" });
  const tp = w.tree.find((p) => p.id === id);
  const project = w.projects.find((p) => p.id === id);
  useCrumbs([{ label: "Projects", to: "/projects" }, { label: tp?.name ?? "Project" }]);
  const setTab = (t: Tab) => void navigate({ to: "/projects/$projectId", params: { projectId: id }, search: { tab: t === "environments" ? undefined : t }, replace: true });

  if (w.isLoading) return <Skeleton rows={6} />;
  if (w.error) return <ErrorNote error={w.error} />;
  if (!tp || !project)
    return (
      <FEmpty icon={<FolderX className="i" />} title="Project not found" action={<Link to="/projects" className="btn sm">All projects</Link>}>
        It was deleted, or you cannot view it.
      </FEmpty>
    );

  const rows = w.rows.filter((r) => r.project.id === id);
  const services = rows.map((r) => r.s);
  const statuses = services.map(svcStatus);
  const running = statuses.filter((s) => s === "running").length;
  const replicas = services.reduce((a, s) => a + replicasOf(s)[0], 0);
  const nodes = new Set(services.flatMap((s) => s.placements.map((p) => p.serverId))).size;
  const buckets = stats.data ?? [];
  const deploys = buckets.reduce((a, b) => a + b.total, 0);
  const failedDeploys = buckets.reduce((a, b) => a + b.failed, 0);
  const firstEnv = tp.envs[0];

  return (
    <>
      <PageHead
        title={
          <>
            <ProjectTile project={project} />
            {tp.name}
          </>
        }
        sub={
          <>
            {project.description || "No description."}
            {project.owner && <span className="faint"> · owned by {project.owner}</span>}
          </>
        }
        actions={
          <>
            <PinToggle kind="project" id={project.id} label={tp.name} />
            <button type="button" className="btn" onClick={() => setDialog("edit")}>
              <Pencil className="i" />
              Edit
            </button>
            <button type="button" className="btn" onClick={() => setDialog("env")}>
              <Plus className="i" />
              Environment
            </button>
            {firstEnv ? (
              <Link to="/services/new" search={{ environment: firstEnv.id }} className="btn pri">
                <Plus className="i" />
                Service
              </Link>
            ) : (
              <button type="button" className="btn pri" disabled title="Add an environment first">
                <Plus className="i" />
                Service
              </button>
            )}
            <button type="button" className="btn ghost" aria-label="Delete project" title={tp.envs.length ? "Delete or move its environments first" : "Delete project"} onClick={() => setDialog("delete")}>
              <Trash2 className="i" />
            </button>
          </>
        }
      />
      <div className="grid g4 mb">
        <Kpi
          label="Environments"
          value={tp.envs.length}
          sub={`${tp.envs.filter((e) => e.protected).length} protected`}
          icon={<Layers className="i" />}
          art={tp.envs.length ? <SegBar parts={tp.envs.map((e, i) => ({ label: e.name, value: e.services.length, color: ENV_COLORS[i % ENV_COLORS.length]! }))} /> : undefined}
        />
        <Kpi
          label="Services"
          value={services.length}
          sub={`${running} running`}
          icon={<Box className="i" />}
          art={
            services.length ? (
              <SegBar
                parts={[
                  { label: "running", value: running, color: "var(--color-ok)" },
                  { label: "completed", value: statuses.filter((s) => s === "completed").length, color: "var(--color-teal)" },
                  { label: "degraded", value: statuses.filter((s) => ["degraded", "deploying", "deploy failed"].includes(s)).length, color: "var(--color-warn)" },
                  { label: "failed", value: statuses.filter((s) => s === "failed").length, color: "var(--color-bad)" },
                  { label: "other", value: statuses.filter((s) => !["running", "completed", "degraded", "deploying", "deploy failed", "failed"].includes(s)).length, color: "var(--color-line-strong)" },
                ]}
              />
            ) : undefined
          }
          tone={statuses.includes("failed") ? "bad" : undefined}
        />
        <Kpi label="Replicas" value={replicas} sub={`across ${nodes} node${nodes === 1 ? "" : "s"}`} icon={<Scale className="i" />} />
        <Kpi
          label="Deploys (7d)"
          value={stats.isError ? "—" : deploys}
          sub={stats.isError ? "Deploy stats unavailable" : deploys ? `${Math.round((1 - failedDeploys / deploys) * 100)}% success` : "none this week"}
          icon={<Rocket className="i" />}
          art={buckets.length ? <MiniBars cap="Deploys per day" bars={buckets.map((b) => ({ value: b.total, color: b.failed ? "var(--color-bad)" : "var(--color-accent)", tip: `${new Date(b.t).toLocaleDateString()}: ${b.total} deploy${b.total === 1 ? "" : "s"}${b.failed ? `, ${b.failed} failed` : ""}` }))} /> : undefined}
        />
      </div>
      <TabBar<Tab>
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "environments", label: "Environments", icon: <Layers className="i" />, count: tp.envs.length },
          { id: "services", label: "Services", icon: <Box className="i" />, count: services.length },
          { id: "activity", label: "Activity", icon: <Activity className="i" /> },
        ]}
      />
      <div className="mt">
        {tab === "environments" ? (
          <div className="grid gauto">
            {tp.envs.map((e) => (
              <EnvCard key={e.id} env={e} projectId={id} cluster={w.clusterOf(e.clusterId)} />
            ))}
            <button type="button" className="card click empty" style={{ borderStyle: "dashed", display: "grid", placeItems: "center", minHeight: 140 }} onClick={() => setDialog("env")}>
              <Plus className="i" />
              <div>{tp.envs.length ? "New environment" : "Add the first environment"}</div>
            </button>
          </div>
        ) : tab === "services" ? (
          <ServicesTable
            rows={rows}
            nest="env"
            storageKey="project-services"
            actions={
              firstEnv && (
                <Link to="/services/new" search={{ environment: firstEnv.id }} className="btn pri sm">
                  <Plus className="i" />
                  <span className="hide-phone">New service</span>
                </Link>
              )
            }
          />
        ) : (
          <ProjectActivity projectId={id} envName={(eid) => tp.envs.find((e) => e.id === eid)?.name} />
        )}
      </div>
      {dialog === "edit" && <ProjectDrawer project={project} onClose={() => setDialog(null)} />}
      {dialog === "env" && <NewEnvironmentDrawer projectId={id} fixedProject onClose={() => setDialog(null)} onCreated={(n) => void navigate({ to: "/projects/$projectId/env/$envId", params: { projectId: id, envId: n.id } })} />}
      {dialog === "delete" && <DeleteProjectConfirm project={project} onClose={() => setDialog(null)} onDeleted={() => void navigate({ to: "/projects" })} />}
    </>
  );
}

function ProjectActivity({ projectId, envName }: { projectId: string; envName: (id: string) => string | undefined }) {
  const feed = useDeploymentFeed({ project: projectId, limit: 50 });
  if (feed.isLoading) return <Skeleton rows={4} />;
  if (feed.isError) return <Hint tone="bad">The deployments feed could not be loaded: {errorText(feed.error)}</Hint>;
  return (
    <Card>
      <DeployTimeline rows={feed.data ?? []} envName={envName} empty="No deployments in this project yet" />
    </Card>
  );
}
