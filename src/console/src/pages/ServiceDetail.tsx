// Service (design/plans/mockups/service.html): health, placement, deploys,
// network, YAML and settings of one service. The SSO "Open ▾" menu and the
// Web UI & access tab, autoscale, node-group targeting and Git builds are not
// built yet (ui-replacement.md); logs open in the bottom dock and on /logs.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { AlertTriangle, Eye, FileCode, Globe, HeartPulse, Layers, Loader2, Play, RotateCw, Rocket, Scale, ScrollText, Settings2, Square, Tag, Trash2, Webhook as WebhookIcon } from "lucide-react";
import { useEffect, useState } from "react";

import { ApiError } from "../api/client";
import { useWorkloads } from "../api/explorer";
import { checkNodes, useDeleteService, useDeployService, usePlaceService, useService, useServiceAction, useServiceExport, useServiceHealth, useSaveService, type ServiceAction } from "../api/hooks";
import { useClusterProfile } from "../api/ingress";
import { useServiceSwarmAction } from "../api/swarm";
import type { Server, Service, ServiceInput } from "../api/types";
import { feedDeployActive, useDeploymentFeed } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import type { AppTab } from "../app/router";
import { useTerminals } from "../app/terminals";
import { errorText, useToast } from "../app/toast";
import { Boundary } from "../components/Boundary";
import { HealthTab } from "../components/health/HealthTab";
import { HealthWarnings } from "../components/health/InstanceHealth";
import { EndpointDialog, type EndpointInitial } from "../components/ingress/EndpointDialog";
import { ServiceRoutes } from "../components/ingress/ServiceRoutes";
import { JobDetail } from "../components/JobsDrawer";
import { LogIngestKeys } from "../components/logs/LogIngestKeys";
import { PinToggle } from "../components/Pins";
import { PlacementDialog } from "../components/PlacementDialog";
import { ReleasesTab } from "../components/deploy/ReleasesTab";
import { WebhooksTab } from "../components/deploy/WebhooksTab";
import { EditBasics } from "../components/service-editor/BasicsSection";
import { ServicesFilePanel } from "../components/service-editor/ServicesFilePanel";
import { cleanInput, containerNameOf, forSwarm, sectionDomId, serviceFacts, toInput } from "../components/service-editor/sections";
import { ServicePods } from "../components/service/ServicePods";
import { ServiceConfig, type SaveProblem } from "../components/service/ServiceConfig";
import { ServiceNodes } from "../components/service/ServiceNodes";
import { ServiceOpen } from "../components/service/ServiceOpen";
import { ServiceStatusStrip } from "../components/service/ServiceStatusStrip";
import { ServiceStrategy } from "../components/service/ServiceStrategy";
import { UnhealthyCopies } from "../components/service/UnhealthyCopies";
import { ServiceSummary } from "../components/service/ServiceSummary";
import { ServiceSwarm } from "../components/service/ServiceSwarm";
import { StackServiceDetail } from "../components/service/StackServiceDetail";
import { isStackService } from "../components/stacks/StackBadge";
import { TagEditor } from "../components/TagEditor";
import { ServiceAddresses } from "../components/service/ServiceAddresses";
import { ServicePorts } from "../components/tunnels/ServicePorts";
import { Confirm, Drawer, ErrorNote, Skeleton, ago, time } from "../components/ui";
import { replicaProblems } from "../lib/explorerTree";
import type { Pod } from "../lib/pods";
import { Card, FEmpty, Hint, StatusBadge, TabBar } from "../components/ui/forge";
import { DeployTimeline, KindBadge, ModeBadge, ProjectTile, schedulerOf } from "../components/workloads/bits";
import { svcStatus } from "../components/workloads/status";
import { shortId } from "../lib/shortId";

/**
 * The port an ingress endpoint should forward to: `listen_port` for native
 * services, the host side of the first published port for containers, else 0
 * (the editor then asks for it).
 */
const ingressPort = (a: Service): number => {
  if (a.runtime !== "container") return a.spec.listen_port ?? 0;
  const first = Array.isArray(a.spec.ports) ? a.spec.ports[0] : undefined;
  const text = typeof first === "string" ? first : "";
  // "8080:80", "0.0.0.0:8080:80/tcp", "8080" → 8080
  const parts = text.split("/")[0]?.split(":") ?? [];
  const host = parts.length >= 2 ? parts[parts.length - 2] : parts[0];
  return Number(host) || 0;
};

/** `/services/$serviceId`; keyed on the id so a draft never carries over to another service. */
export function ServiceDetail() {
  const { serviceId } = useParams({ from: "/services/$serviceId" });
  return <ServicePage key={serviceId} appId={serviceId} />;
}

type Bulk = "stop" | "start" | "restart";

function ServicePage({ appId }: { appId: string }) {
  const { tab: tabParam } = useSearch({ from: "/services/$serviceId" });
  const app = useService(appId);
  const w = useWorkloads();
  const nodes = w.servers;
  const save = useSaveService();
  const place = usePlaceService();
  const deploy = useDeployService();
  const act = useServiceAction();
  const del = useDeleteService();
  const toast = useToast();
  const navigate = useNavigate();
  const terminals = useTerminals();
  // `undefined` until the first edit: the form shows the saved service, so there is nothing to sync.
  const [draft, setDraft] = useState<ServiceInput>();
  const [saving, setSaving] = useState<"save" | "deploy" | null>(null);
  const [saveProblem, setSaveProblem] = useState<SaveProblem | null>(null);
  const [job, setJob] = useState<string>();
  const [confirm, setConfirm] = useState<Bulk | "deploy" | "delete" | null>(null);
  const [bulkBusy, setBulkBusy] = useState<Bulk | null>(null);
  const [removing, setRemoving] = useState<string>();
  const [deployOut, setDeployOut] = useState<string>();
  const [placing, setPlacing] = useState<Server>();
  const [expose, setExpose] = useState(false);
  // The tab lives in the URL (`?tab=`), so links and reloads land on the right one.
  const tab: AppTab = tabParam ?? "overview";
  const setTab = (t: AppTab) => void navigate({ to: "/services/$serviceId", params: { serviceId: appId }, search: { tab: t === "overview" ? undefined : t }, replace: true });
  // The Health tab stays mounted once opened, so its draft survives tab switches.
  const [healthSeen, setHealthSeen] = useState(false);
  const [healthDirty, setHealthDirty] = useState(false);
  useEffect(() => {
    if (tab === "health") setHealthSeen(true);
  }, [tab]);

  const a = app.data;
  const row = w.rows.find((r) => r.s.id === appId);
  const env = w.environments.find((n) => n.id === a?.environment_id);
  const project = w.projects.find((p) => p.id === env?.project_id);
  // The service names its place even when the caller may not open it; without access there is no link.
  const envName = env?.name ?? a?.environment_name ?? undefined;
  const projectName = project?.name ?? a?.project_name;
  const cluster = w.clusterOf(env?.cluster_id);
  // Per-node health; hidden entirely when the server has no health endpoint (404) or denies it.
  const health = useServiceHealth(a && !isStackService(a) ? a.id : undefined, { live: true });
  const profile = useClusterProfile(env?.cluster_id ?? undefined, { retry: false });
  const deploys = useDeploymentFeed({ service: appId, limit: 5 });
  const swarm = cluster?.mode === "swarm";
  const swarmAct = useServiceSwarmAction(appId);
  const saved = a && !isStackService(a) ? forSwarm(toInput(a), swarm) : undefined;
  const form = draft ?? saved;
  const dirty = !!draft && !!saved && JSON.stringify(saved) !== JSON.stringify(draft);
  useCrumbs([
    { label: "Projects", to: "/projects" },
    ...(project ? [{ label: project.name, to: `/projects/${project.id}` }] : projectName ? [{ label: projectName }] : []),
    ...(env ? [{ label: env.name, to: `/projects/${env.project_id ?? "unassigned"}/env/${env.id}` }] : envName ? [{ label: envName }] : []),
    { label: a?.name ?? "Service" },
  ]);

  if (app.isLoading) return <Skeleton rows={6} />;
  if (a && isStackService(a)) return <StackServiceDetail a={a} env={env} />;
  if (!a || !form) {
    return app.error && !(app.error instanceof ApiError && app.error.status === 404) ? (
      <ErrorNote error={app.error} />
    ) : (
      <FEmpty icon={<Layers className="i" />} title="Service not found" action={<Link to="/services" className="btn sm">All services</Link>}>
        It was deleted, or you cannot view it.
      </FEmpty>
    );
  }

  const instances = Array.isArray(a.instances) ? a.instances : [];
  const facts = serviceFacts(a.spec.environment ?? envName ?? "", a.name, a.adopted_from);
  const hostOf = (id: string) => nodes.find((n) => n.id === id)?.hostname ?? shortId(id);
  const openLogs = (serverId: string) => terminals.openLogs({ source: "service", appId: a.id, serverId, name: a.name, node: hostOf(serverId) });
  const status = row ? svcStatus(row.s) : "unknown";
  const rollout = deploys.data?.find((d) => d.source === "release" && feedDeployActive(d));
  const containerOf = (server: string) => row?.s.pods.find((p) => p.serverId === server && p.serving)?.name ?? containerNameOf(a, envName);
  const openPod = (p: Pod, logs?: "logs") =>
    a.runtime === "container"
      ? void navigate({ to: "/nodes/$nodeId/containers/$containerId", params: { nodeId: p.serverId, containerId: p.name }, search: logs ? { tab: logs } : {} })
      : void navigate({ to: "/nodes/$nodeId", params: { nodeId: p.serverId }, search: { tab: "services" } });
  // The server lists the nodes the caller may open a shell on.
  const shellOf = (p: Pod) => {
    const node = nodes.find((n) => n.id === p.serverId);
    if (!node || !a.shell_targets?.some((t) => t.server_id === p.serverId)) return undefined;
    return () => (a.runtime === "container" ? void terminals.openContainer(node, { id: p.name, name: p.name }) : terminals.open(node));
  };
  const setPlacement = (server: string, role: string | null, onDone?: () => void) => {
    const list = instances.filter((i) => i.server_id !== server).map((i) => ({ server_id: i.server_id, role: i.role as string }));
    if (role) list.push({ server_id: server, role });
    place.mutate(
      { id: a.id, placements: list },
      {
        onSuccess: () => {
          onDone?.();
          // A question that fails is passed over: the deploy checks again and refuses.
          checkNodes(a.id, list.map((p) => p.server_id)).then((gaps) => gaps.forEach((g) => toast(`${g.message}. A deploy is refused until then.`, "error")), () => undefined);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  };
  const replicas = instances.filter((i) => i.role !== "standby").length;
  const deployedSomewhere = instances.some((i) => i.status !== "pending");
  const deployNote = (jobs: number) => (a.deploy_strategy?.active ? `Started a ${a.deploy_strategy.strategy} release` : `Deploying to ${jobs} node${jobs === 1 ? "" : "s"}`);
  const deployNow = () =>
    swarm
      ? swarmAct.mutate({ kind: "deploy" }, { onSuccess: () => toast("Deploying to the swarm"), onError: (e) => toast(errorText(e), "error") })
      : deploy.mutate(a.id, { onSuccess: (jobs) => toast(deployNote(jobs.length)), onError: (e) => toast(errorText(e), "error") });
  const deployBusy = deploy.isPending || swarmAct.isPending;
  const deployWhy = dirty ? "Save changes first" : a.can_deploy === false ? "Needs the deploy permission on this environment" : !swarm && instances.length === 0 ? "Choose nodes on the Placement tab first" : undefined;
  const clusterId = env?.cluster_id ?? undefined;
  const noProfile = !!clusterId && profile.isSuccess && !profile.data?.profile?.ingress;
  const exposeWhy = !clusterId ? "This environment has no cluster; the endpoint needs hand-picked edge nodes" : noProfile ? "The cluster has no ingress profile yet (Ingress → Profile)" : undefined;
  const exposeInitial = (): EndpointInitial => {
    const port = ingressPort(a);
    return { name: a.name, targets: [{ kind: "app", service_id: a.id, port }], balance: "round_robin", hideBalance: replicas < 2, focusPort: !port };
  };
  const openIngress = () => (clusterId ? void navigate({ to: "/ingress", search: { cluster: clusterId } }) : void navigate({ to: "/ingress" }));

  const run = (server: string, action: ServiceAction) =>
    act.mutate(
      { id: a.id, server, action, tail: 500 },
      {
        onSuccess: (r) => {
          setJob(r.job_id);
          if (r.status === "failed") toast(r.error ?? `${action} failed`, "error");
          else toast(r.status === "running" ? `${action} started on ${hostOf(server)}` : `${action} done on ${hostOf(server)}`);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );
  // Stop, start or restart on every deployed node, one request per node.
  const runAll = async (action: Bulk) => {
    const targets = instances.filter((i) => i.status !== "pending");
    setBulkBusy(action);
    setConfirm(null);
    const failed: string[] = [];
    for (const i of targets) {
      try {
        const r = await act.mutateAsync({ id: a.id, server: i.server_id, action });
        if (r.status === "failed") failed.push(`${hostOf(i.server_id)}: ${r.error ?? "failed"}`);
      } catch (e) {
        failed.push(`${hostOf(i.server_id)}: ${errorText(e)}`);
      }
    }
    setBulkBusy(null);
    if (failed.length) toast(`${action} failed on ${failed.join("; ")}`, "error");
    else toast(`${action} sent to ${targets.length} node${targets.length === 1 ? "" : "s"}`);
  };
  const deployed = instances.filter((i) => i.status !== "pending");
  const allStopped = deployed.length > 0 && deployed.every((i) => i.desired === "stopped");
  const failedInst = instances.find((i) => i.status === "failed" || i.status === "stranded");
  const problems = replicaProblems(row?.s.placements ?? []);
  const missing = problems.down;
  const nodeNames = deployed.map((i) => hostOf(i.server_id)).join(", ");

  return (
    <>
      <div className="phead">
        <div className="ph-t">
          <h1>
            <ProjectTile project={project} letter={a.name[0]} />
            <span className="trunc" title={a.name}>
              {a.name}
            </span>
            <StatusBadge status={status} />
          </h1>
          <p className="row wrap" style={{ gap: 6 }}>
            <KindBadge runtime={a.runtime} />
            {(a.spec.image || a.spec.command) && (
              <span className="mono sm trunc" style={{ maxWidth: 420 }} title={a.spec.image || a.spec.command}>
                {a.spec.image || a.spec.command}
              </span>
            )}
            {cluster && <ModeBadge cluster={cluster} />}
            <span className="faint sm" title={time(a.updated_at)}>
              updated {ago(a.updated_at)}
            </span>
          </p>
        </div>
        <div className="acts">
          <PinToggle kind="service" id={a.id} label={a.name} />
          <ServiceOpen app={a} nodes={nodes} onLogs={openLogs} />
          {!swarm &&
            deployed.length > 0 &&
            (allStopped ? (
              <button type="button" className="btn" disabled={!!bulkBusy || a.can_deploy === false} onClick={() => void runAll("start")}>
                {bulkBusy === "start" ? <Loader2 className="i animate-spin" /> : <Play className="i" />}
                Start
              </button>
            ) : (
              <button type="button" className="btn" disabled={!!bulkBusy || a.can_deploy === false} title={a.can_deploy === false ? "Needs the deploy permission" : undefined} onClick={() => setConfirm("stop")}>
                {bulkBusy === "stop" ? <Loader2 className="i animate-spin" /> : <Square className="i" />}
                Stop
              </button>
            ))}
          {!swarm && deployed.length > 0 && (
            <button type="button" className="btn" disabled={!!bulkBusy || a.can_deploy === false} onClick={() => setConfirm("restart")}>
              {bulkBusy === "restart" ? <Loader2 className="i animate-spin" /> : <RotateCw className="i" />}
              Restart
            </button>
          )}
          <span title={deployWhy ?? (swarm ? "Create or update the Docker service in the swarm" : a.deploy_strategy?.active ? `Start a ${a.deploy_strategy.strategy} release` : "Deploy to every node")} className="inline-flex">
            <button type="button" className="btn pri" disabled={deployBusy || !!deployWhy} onClick={() => setConfirm("deploy")}>
              {deployBusy ? <Loader2 className="i animate-spin" /> : <Rocket className="i" />}
              Deploy
            </button>
          </span>
        </div>
      </div>
      {failedInst && (
        <div className="mb">
          <Hint tone="bad" icon={<AlertTriangle className="i" />}>
            The last deploy failed on <b>{hostOf(failedInst.server_id)}</b>
            {failedInst.last_error ? (
              <>
                : <span className="mono">{failedInst.last_error}</span>
              </>
            ) : (
              "."
            )}{" "}
            <button type="button" className="linkbtn" onClick={() => setDeployOut(failedInst.server_id)}>
              Show output
            </button>{" "}
            ·{" "}
            <button type="button" className="linkbtn" onClick={() => setTab("deployments")}>
              Roll back on Deployments
            </button>
          </Hint>
        </div>
      )}
      {!failedInst && missing.length > 0 && (
        <div className="mb">
          <Hint tone="warn" icon={<Scale className="i" />}>
            {missing.length} of {replicas} replica{replicas === 1 ? "" : "s"} not running: {missing.map((p) => `${p.node} (${p.label})`).join(", ")}.{" "}
            <button type="button" className="linkbtn" onClick={() => setTab("placement")}>
              Check placement
            </button>
          </Hint>
        </div>
      )}
      {!failedInst && problems.failing.length > 0 && (
        <div className="mb">
          <Hint tone="warn" icon={<AlertTriangle className="i" />}>
            Running but failing its health check on {problems.failing.map((p) => `${p.node} (${p.check})`).join(", ")}.{" "}
            <button type="button" className="linkbtn" onClick={() => setTab("health")}>
              Check health
            </button>
          </Hint>
        </div>
      )}
      {a.adopted_from && (
        <div className="mb">
          <Hint>
            Adopted from container <span className="mono select-all">{a.adopted_from}</span>; the first deploy replaces it with a Forge-managed container.
          </Hint>
        </div>
      )}
      {a.secrets_changed_at != null && (
        <div className="mb">
          <Hint tone="warn">A vault item this service mounts as a file changed {ago(a.secrets_changed_at)}. Its nodes still have the old value: deploy it again.</Hint>
        </div>
      )}
      <TabBar<AppTab>
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "overview", label: "Overview", icon: <Eye className="i" /> },
          { id: "placement", label: swarm ? "Swarm" : "Placement", icon: <Scale className="i" />, count: swarm ? undefined : instances.length },
          { id: "deployments", label: "Deployments", icon: <Rocket className="i" /> },
          { id: "health", label: healthDirty ? "Health •" : "Health", icon: <HeartPulse className="i" /> },
          { id: "network", label: "Network", icon: <Globe className="i" /> },
          { id: "yaml", label: "YAML", icon: <FileCode className="i" /> },
          { id: "settings", label: dirty ? "Settings •" : "Settings", icon: <Settings2 className="i" /> },
        ]}
      />
      <div className="mt">
        {tab !== "health" && <HealthWarnings warnings={health.data?.warnings} hostOf={hostOf} />}
        {healthSeen && (
          <div hidden={tab !== "health"}>
            <Boundary label="the health tab">
              <HealthTab app={a} onDirtyChange={setHealthDirty} />
            </Boundary>
          </div>
        )}
        <div key={tab} className="view-enter" hidden={tab === "health"}>
          <Boundary label={`the ${tab} tab`}>
            {tab === "health" ? null : tab === "overview" ? (
              <div className="col" style={{ gap: 14 }}>
                <ServiceStatusStrip a={a} nodes={nodes} health={health.data?.instances} latest={deploys.data?.[0]} onLogKeys={() => setTab("settings")} />
                <div className="split">
                  <div className="col" style={{ gap: 14 }}>
                    <Card title={swarm ? "Swarm tasks" : `Pods · ${row?.s.pods.length ?? instances.length}`} aside={<button type="button" className="btn sm" onClick={() => setTab("placement")}><Scale className="i" />{swarm ? "Swarm" : "Placement"}</button>}>
                      {instances.length ? (
                        row && (
                          <ServicePods
                            s={row.s}
                            rollout={rollout}
                            acting={act.isPending ? { serverId: act.variables.server, action: act.variables.action } : undefined}
                            onAction={run}
                            onLogs={openLogs}
                            shellOf={shellOf}
                            onOutput={setDeployOut}
                            onRollout={() => setTab("deployments")}
                            onOpen={openPod}
                            denied={a.can_deploy === false ? "Needs the deploy permission on this environment" : undefined}
                          />
                        )
                      ) : swarm ? (
                        <p className="sm muted" style={{ margin: 0 }}>Docker Swarm places the tasks; see the Swarm tab for where they run.</p>
                      ) : (
                        <FEmpty icon={<Layers className="i" />} title="Not placed yet" action={<button type="button" className="btn sm pri" onClick={() => setTab("placement")}>Choose nodes</button>}>
                          Pick the nodes it runs on, then deploy.
                        </FEmpty>
                      )}
                    </Card>
                    {job && (
                      <Card title="Last action" aside={<button type="button" className="linkbtn" onClick={() => setJob(undefined)}>Dismiss</button>}>
                        <JobDetail id={job} />
                      </Card>
                    )}
                  </div>
                  <div className="col" style={{ gap: 14 }}>
                    <Card title="Details">
                      <dl className="dl sm mb">
                        <dt>Project</dt>
                        <dd>{project ? <Link to="/projects/$projectId" params={{ projectId: project.id }}>{project.name}</Link> : (projectName ?? "—")}</dd>
                        <dt>Environment</dt>
                        <dd>{env ? <Link to="/projects/$projectId/env/$envId" params={{ projectId: env.project_id ?? "unassigned", envId: env.id }}>{env.name}</Link> : (envName ?? "—")}</dd>
                        <dt>Cluster</dt>
                        <dd>{cluster ? <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }}>{cluster.name}</Link> : "—"}</dd>
                        <dt>Managed with</dt>
                        <dd className="muted">{a.runtime === "systemd" ? "systemctl via the agent" : swarm ? "docker service on a manager" : `docker run on each node, ${schedulerOf(cluster).toLowerCase()}`}</dd>
                      </dl>
                      <ServiceSummary a={a} environmentName={envName} containerOf={containerOf} nodeName={hostOf} />
                    </Card>
                    <Card title="Recent deploys" aside={<button type="button" className="linkbtn" onClick={() => setTab("deployments")}>All</button>}>
                      {deploys.isError ? (
                        <span className="sm muted">Deploy history unavailable: {errorText(deploys.error)}</span>
                      ) : deploys.isPending ? (
                        <Skeleton rows={2} />
                      ) : deploys.data.length ? (
                        <DeployTimeline rows={deploys.data} single />
                      ) : (
                        <span className="sm muted">No deploys yet.</span>
                      )}
                    </Card>
                  </div>
                </div>
              </div>
            ) : tab === "placement" ? (
              swarm ? (
                <ServiceSwarm
                  a={a}
                  onEditSettings={() => {
                    setTab("settings");
                    // The editor mounts on the next render; then scroll to its Swarm section.
                    window.setTimeout(() => document.getElementById(sectionDomId("swarm"))?.scrollIntoView({ behavior: "smooth", block: "start" }), 60);
                  }}
                />
              ) : (
                <Card title={`Nodes · ${instances.length}`} flush>
                  <ServiceNodes
                    a={a}
                    nodes={nodes}
                    health={health.data ? health.data.instances : undefined}
                    containerOf={a.runtime === "container" ? containerOf : undefined}
                    onLogs={openLogs}
                    onAction={run}
                    onRole={(server, role) => setPlacement(server, role, () => toast(`${hostOf(server)} is now a ${role === "standby" ? "standby" : "replica"}. Apply the endpoint again to update the ingress.`))}
                    onRemove={(i) => (i.status === "pending" ? setPlacement(i.server_id, null) : setRemoving(i.server_id))}
                    onDeployOutput={setDeployOut}
                    onAdd={(n) => (instances.length ? setPlacing(n) : setPlacement(n.id, "active"))}
                  />
                </Card>
              )
            ) : tab === "deployments" ? (
              <ReleasesTab app={a} swarm={swarm} />
            ) : tab === "network" ? (
              <div className="col" style={{ gap: 14 }}>
                <ServiceRoutes app={a} onExpose={noProfile ? undefined : () => setExpose(true)} note={exposeWhy} onOpenIngress={openIngress} />
                <div className="grid items-start gap-3.5 lg:grid-cols-[2fr_3fr]">
                  <ServiceAddresses app={a} environment={envName} clusterId={clusterId} />
                  <ServicePorts kind="app" service={a.id} />
                </div>
              </div>
            ) : tab === "yaml" ? (
              <ServiceYamlTab id={a.id} environmentId={a.environment_id} />
            ) : (
              <div className="col" style={{ gap: 14 }}>
                <ServiceConfig
                  a={a}
                  form={form}
                  dirty={dirty}
                  onChange={setDraft}
                  onDiscard={() => {
                    setDraft(undefined);
                    setSaveProblem(null);
                  }}
                  problem={saveProblem}
                  onReload={async () => {
                    await app.refetch();
                    setDraft(undefined);
                    setSaveProblem(null);
                  }}
                  saving={saving}
                  swarm={swarm}
                  basics={<EditBasics service={a} environment={env} project={project} cluster={cluster} nodeNameOf={hostOf} />}
                  facts={facts}
                  extras={[
                    ...(a.deploy_strategy && !swarm ? [{ id: "strategy", label: "Release strategy", icon: Rocket, hint: "How a deploy replaces the running copy.", node: <ServiceStrategy a={a} /> }] : []),
                    ...(a.traffic && !swarm ? [{ id: "traffic", label: "Unhealthy copies", icon: HeartPulse, hint: "What endpoints do with a copy whose checks fail.", node: <UnhealthyCopies a={a} nodeNameOf={hostOf} /> }] : []),
                    { id: "triggers", label: "Deploy triggers", icon: WebhookIcon, hint: "Deploy from CI.", node: <WebhooksTab target={{ kind: "service", id: a.id }} targetName={a.name} inset /> },
                    { id: "logging", label: "Logging", icon: ScrollText, hint: "Structured log ingest.", node: <LogIngestKeys appId={a.id} appName={a.name} inset /> },
                    { id: "tags", label: "Tags", icon: Tag, hint: "Labels for search and filters.", node: <TagEditor kind="service" id={a.id} /> },
                    {
                      id: "danger",
                      label: "Danger zone",
                      icon: AlertTriangle,
                      hint: "Expose or delete the service.",
                      node: (
                        <div>
                        <div className="setrow">
                          <div className="grow">
                            <b>Expose through ingress</b>
                            <p>{exposeWhy ?? "Create an ingress endpoint that forwards to this service."}</p>
                          </div>
                          <button type="button" className="btn sm" disabled={noProfile} onClick={() => setExpose(true)}>
                            <Globe className="i" />
                            Expose
                          </button>
                        </div>
                        <div className="setrow">
                          <div className="grow">
                            <b>Delete service</b>
                            <p>{deployedSomewhere ? (swarm ? "Remove it from the swarm first (Swarm tab → Remove)." : "Remove it from its nodes first (Placement → ⋯ → Remove from node).") : "Deletes the definition and its sealed secrets."}</p>
                          </div>
                          <span title={deployedSomewhere ? "Remove it from its nodes first" : undefined}>
                            <button type="button" className="btn sm danger" disabled={deployedSomewhere} onClick={() => setConfirm("delete")}>
                              <Trash2 className="i" />
                              Delete
                            </button>
                          </span>
                        </div>
                        </div>
                      ),
                    },
                  ]}
                  onSave={async (andDeploy) => {
                    setSaving(andDeploy ? "deploy" : "save");
                    setSaveProblem(null);
                    let ok = false;
                    try {
                      await save.mutateAsync({ id: a.id, ...cleanInput(form) });
                      ok = true;
                      setDraft(undefined);
                      if (andDeploy && swarm) {
                        await swarmAct.mutateAsync({ kind: "deploy" });
                        toast("Saved; deploying to the swarm");
                      } else if (andDeploy) {
                        const jobs = await deploy.mutateAsync(a.id);
                        toast(`Saved. ${deployNote(jobs.length)}`);
                      } else toast("Saved. Deploy applies it to the nodes.");
                    } catch (e) {
                      // Conflicts and validation errors stay next to the form with the user's input kept.
                      if (!ok && e instanceof ApiError && e.status === 409) setSaveProblem({ kind: "conflict", message: e.message });
                      else if (!ok && e instanceof ApiError && e.status === 400) setSaveProblem({ kind: "invalid", message: e.message });
                      else toast(errorText(e), "error");
                    } finally {
                      setSaving(null);
                    }
                  }}
                />
              </div>
            )}
          </Boundary>
        </div>
      </div>
      {deployOut &&
        (() => {
          const inst = instances.find((x) => x.server_id === deployOut);
          return (
            <Drawer open onOpenChange={(o) => !o && setDeployOut(undefined)} title={`Deployment output · ${a.name} on ${hostOf(deployOut)}`} wide>
              {inst?.last_job_id ? (
                <div className="col" style={{ gap: 8 }}>
                  <p className="xs muted" style={{ margin: 0 }}>
                    The last job on this node ({inst.status}); output streams while it runs.
                  </p>
                  <JobDetail id={inst.last_job_id} />
                </div>
              ) : (
                <p className="sm muted">Nothing has run on this node yet. Deploy the service to see its output here.</p>
              )}
            </Drawer>
          );
        })()}
      {placing && (
        <PlacementDialog
          app={a}
          node={placing}
          busy={place.isPending}
          onClose={() => setPlacing(undefined)}
          onConfirm={(role) =>
            setPlacement(placing.id, role, () => {
              toast(`${a.name} runs on ${placing.hostname} as a ${role === "standby" ? "standby" : "replica"} after the next Deploy`);
              setPlacing(undefined);
            })
          }
        />
      )}
      {expose && (
        <EndpointDialog
          clusterId={clusterId}
          members={profile.data?.members ?? []}
          initial={exposeInitial()}
          onClose={() => setExpose(false)}
          onSaved={(s) => toast(`Endpoint ${s.name} saved. Apply it to the edges on the Ingress page.`, "ok", { label: "Open Ingress", onSelect: openIngress })}
        />
      )}
      <Confirm
        open={!!removing}
        onOpenChange={(o) => !o && setRemoving(undefined)}
        title={`Remove ${a.name} from ${removing ? hostOf(removing) : ""}?`}
        body="Stops it and deletes its unit/container and environment file on the node. Code and data under /srv/forge/apps are kept."
        confirmLabel="Remove"
        onConfirm={() => {
          if (removing) run(removing, "remove");
          setRemoving(undefined);
        }}
      />
      <Confirm
        open={confirm === "stop" || confirm === "restart"}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={`${confirm === "stop" ? "Stop" : "Restart"} ${a.name}?`}
        confirmLabel={confirm === "stop" ? "Stop" : "Restart"}
        onConfirm={() => (confirm === "stop" || confirm === "restart") && void runAll(confirm)}
        body={
          <div className="space-y-2 text-sm-dense">
            <p>
              {confirm === "stop" ? "Stops" : "Restarts"} {a.name} on {deployed.length} node{deployed.length === 1 ? "" : "s"} ({nodeNames}).{" "}
              {confirm === "stop" ? "It stays stopped (also after a node reboot) until you start it again." : deployed.length === 1 ? "Expect a short outage while it restarts." : "Each node restarts on its own; clients may see errors from a node while it restarts."}
            </p>
            {confirm === "stop" && <p className="faint">Ingress endpoints that forward to it return errors while it is stopped.</p>}
          </div>
        }
      />
      <Confirm
        open={confirm === "deploy"}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={`Deploy ${a.name}?`}
        confirmLabel="Deploy"
        confirmVariant="primary"
        onConfirm={() => {
          setConfirm(null);
          deployNow();
        }}
        body={<DeployNote a={a} environment={envName} nodes={swarm ? undefined : instances.map((i) => hostOf(i.server_id))} />}
      />
      <Confirm
        open={confirm === "delete"}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={`Delete ${a.name}?`}
        confirmLabel="Delete"
        busy={del.isPending}
        body={deployedSomewhere ? "Remove it from its nodes first." : "Deletes the definition and its sealed secrets. Nothing runs anywhere, so no traffic is affected."}
        disabled={deployedSomewhere}
        onConfirm={() =>
          del.mutate(a.id, {
            onSuccess: () => {
              toast(`${a.name} deleted`);
              void navigate(env ? { to: "/projects/$projectId/env/$envId", params: { projectId: env.project_id ?? "unassigned", envId: env.id } } : { to: "/services" });
            },
            onError: (e) => toast(errorText(e), "error"),
          })
        }
      />
    </>
  );
}

/** What **Deploy** is about to do: which image, where, and whether requests fail meanwhile. `nodes` absent: Docker Swarm places it. */
function DeployNote({ a, environment, nodes }: { a: Service; environment?: string; nodes?: string[] }) {
  const what = a.spec.image || a.spec.command;
  return (
    <div className="space-y-2 text-sm-dense">
      <p>
        Deploys <span className="mono break-all">{what}</span>
        {environment && (
          <>
            {" "}
            to <b>{environment}</b>
          </>
        )}
        {nodes && ` on ${nodes.join(", ")}`}.
      </p>
      <p className="faint">
        {!nodes
          ? "Docker Swarm updates its tasks as the service's update settings say."
          : a.deploy_strategy?.active
            ? `Starts a ${a.deploy_strategy.strategy} release: the running copy serves until the new one is ready.`
            : "Replaces the running copy in place, with a short interruption."}
      </p>
    </div>
  );
}

/** The YAML tab: the service as a services file (export), planned and applied in place. */
function ServiceYamlTab({ id, environmentId }: { id: string; environmentId: string }) {
  const q = useServiceExport(id);
  if (q.isLoading) return <Skeleton rows={6} />;
  if (q.error) return <ErrorNote error={q.error} />;
  const yaml = q.data?.yaml ?? "";
  return <ServicesFilePanel key={yaml} environmentId={environmentId} initial={yaml} onApplied={() => void q.refetch()} />;
}
