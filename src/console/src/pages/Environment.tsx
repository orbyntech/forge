// Environment (design/plans/mockups/environment.html): one stage of a
// project, its services, deploys and settings. Variables, preview expiry and
// the node-group placement map are not built yet (ui-replacement.md); logs and
// domains open their own pages filtered to this environment.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { ArrowRightLeft, Box, Globe, Layers, LayoutGrid, Loader2, Lock, Plus, RotateCw, Rocket, Rows3, ScrollText, Settings2 } from "lucide-react";
import { useState } from "react";

import { useWorkloads, type WorkloadRow } from "../api/explorer";
import type { Environment as Env } from "../api/types";
import { useDeploymentFeed, usePromoteEnvironment, useRedeployEnvironment, useUpdateEnvironment, type PromoteResult } from "../api/workloads";
import { useCrumbs } from "../app/crumbs";
import { usePref } from "../app/prefs";
import type { ENV_TABS } from "../app/router";
import { errorText, useToast } from "../app/toast";
import { TagEditor } from "../components/TagEditor";
import { DeleteEnvironmentConfirm, MoveEnvironmentDrawer, NewEnvironmentDrawer, RenameEnvironmentDrawer, SetProjectDrawer } from "../components/EnvironmentDialogs";
import { Confirm, Drawer, ErrorNote, Select, Skeleton } from "../components/ui";
import { Card, FEmpty, Hint, PageHead, Pill, TabBar } from "../components/ui/forge";
import { AddServiceCard, DeployTimeline, ModeBadge, ServiceCard, ServicesTable, Toggle, schedulerOf } from "../components/workloads/bits";
import { svcStatus } from "../components/workloads/status";
import { shortId } from "../lib/shortId";

type Tab = (typeof ENV_TABS)[number];
type View = "cards" | "table";
const decodeView = (raw: string | null): View => (raw === "table" ? "table" : "cards");

/** `/projects/$projectId/env/$envId`; keyed on the environment so dialogs never carry over. */
export function Environment() {
  const { projectId, envId } = useParams({ from: "/projects/$projectId/env/$envId" });
  return <EnvironmentPage key={envId} projectId={projectId} envId={envId} />;
}

function EnvironmentPage({ projectId, envId }: { projectId: string; envId: string }) {
  const { tab = "services" } = useSearch({ from: "/projects/$projectId/env/$envId" });
  const navigate = useNavigate();
  const toast = useToast();
  const w = useWorkloads();
  const redeploy = useRedeployEnvironment();
  const [dialog, setDialog] = useState<"new-env" | "redeploy" | "promote" | null>(null);
  // Environments created before projects were required live under `/projects/unassigned/…`.
  const tp = w.tree.find((p) => (p.id ?? "unassigned") === projectId);
  const te = tp?.envs.find((e) => e.id === envId);
  const env = w.environments.find((e) => e.id === envId);
  useCrumbs([{ label: "Projects", to: "/projects" }, ...(tp ? [tp.id ? { label: tp.name, to: `/projects/${projectId}` } : { label: tp.name }] : []), { label: te?.name ?? "Environment" }]);
  const setTab = (t: Tab) => void navigate({ to: "/projects/$projectId/env/$envId", params: { projectId, envId }, search: { tab: t === "services" ? undefined : t }, replace: true });

  if (w.isLoading) return <Skeleton rows={6} />;
  if (w.error) return <ErrorNote error={w.error} />;
  if (!tp || !te || !env)
    return (
      <FEmpty icon={<Layers className="i" />} title="Environment not found" action={<Link to="/projects/$projectId" params={{ projectId }} className="btn sm">Back to the project</Link>}>
        It was deleted, moved to another project, or you cannot view it.
      </FEmpty>
    );

  const cluster = w.clusterOf(env.cluster_id);
  const rows = w.rows.filter((r) => r.env.id === envId);
  const siblings = tp.envs.filter((e) => e.id !== envId);
  const doRedeploy = () =>
    redeploy.mutate(envId, {
      onSuccess: ({ job_ids, skipped }) => {
        toast(`Started ${job_ids.length} job${job_ids.length === 1 ? "" : "s"} in ${te.name}`);
        if (skipped.length) toast(`Skipped ${skipped.length}: ${skipped.map((k) => `${k.service} (${k.reason})`).join(", ")}`, "error");
        setDialog(null);
      },
      onError: (e) => toast(errorText(e), "error"),
    });

  return (
    <>
      <div className="envtabs" role="navigation" aria-label="Environments">
        {tp.envs.map((x) => (
          <Link key={x.id} to="/projects/$projectId/env/$envId" params={{ projectId, envId: x.id }} className={`envtab ${x.id === envId ? "on" : ""}`} aria-current={x.id === envId ? "page" : undefined}>
            <Layers className="i" />
            {x.name}
            {x.protected && <Lock className="i faint" aria-label="protected" />}
            <span className="badge">{x.services.length}</span>
          </Link>
        ))}
        <button type="button" className="envtab" aria-label="New environment" title="New environment" onClick={() => setDialog("new-env")}>
          <Plus className="i" />
        </button>
      </div>
      <PageHead
        title={`${tp.name} / ${te.name}`}
        sub={
          <span className="row wrap" style={{ gap: 6 }}>
            {cluster ? (
              <>
                On <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }}>{cluster.name}</Link> <ModeBadge cluster={cluster} /> · {schedulerOf(cluster)}
              </>
            ) : (
              <span className="text-warn">No cluster: move it to one in Settings.</span>
            )}
          </span>
        }
        actions={
          <>
            <Link to="/logs" search={{ services: rows.map((r) => r.s.id).join(",") || undefined }} className="btn" title="Logs of every service in this environment">
              <ScrollText className="i" />
              Logs
            </Link>
            <button type="button" className="btn" disabled={!rows.length} title={rows.length ? "Redeploy every service as a rolling update" : "No services to redeploy"} onClick={() => setDialog("redeploy")}>
              <RotateCw className="i" />
              Redeploy
            </button>
            <button type="button" className="btn" disabled={!siblings.length} title={siblings.length ? "Copy another environment's services onto this one" : "The project has no other environment to promote from"} onClick={() => setDialog("promote")}>
              <ArrowRightLeft className="i" />
              Promote
            </button>
            <Link to="/services/new" search={{ environment: envId }} className="btn pri">
              <Plus className="i" />
              Service
            </Link>
          </>
        }
      />
      {env.protected && (
        <div className="mb">
          <Hint icon={<Lock className="i" />}>Protected: turning protection off asks for MFA, and the environment is marked as production everywhere it appears.</Hint>
        </div>
      )}
      <TabBar<Tab>
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "services", label: "Services", icon: <Box className="i" />, count: rows.length },
          { id: "deployments", label: "Deployments", icon: <Rocket className="i" /> },
          { id: "settings", label: "Settings", icon: <Settings2 className="i" /> },
        ]}
      />
      <div className="mt">
        {tab === "services" ? <ServicesTab rows={rows} envId={envId} /> : tab === "deployments" ? <EnvDeploys envId={envId} /> : <EnvSettings env={env} serviceCount={rows.length} clusterName={cluster?.name} projectName={tp.name} onDeleted={() => void navigate({ to: "/projects/$projectId", params: { projectId } })} />}
      </div>
      {dialog === "new-env" && <NewEnvironmentDrawer projectId={projectId} fixedProject onClose={() => setDialog(null)} onCreated={(n) => void navigate({ to: "/projects/$projectId/env/$envId", params: { projectId, envId: n.id } })} />}
      <Confirm
        open={dialog === "redeploy"}
        onOpenChange={(o) => !o && setDialog(null)}
        title={`Redeploy all of ${te.name}?`}
        confirmLabel="Redeploy"
        busy={redeploy.isPending}
        onConfirm={doRedeploy}
        body={
          <div className="space-y-2 text-sm-dense">
            <p>
              Redeploys all {rows.length} service{rows.length === 1 ? "" : "s"} in {tp.name} / {te.name} as rolling updates, each as its own job. Services with one node have a short outage while they restart.
            </p>
            <p className="faint">{rows.map((r) => r.s.name).join(", ")}</p>
          </div>
        }
      />
      {dialog === "promote" && <PromoteDrawer target={te.name} targetId={envId} sources={siblings.map((e) => ({ id: e.id, name: e.name }))} onClose={() => setDialog(null)} />}
    </>
  );
}

function ServicesTab({ rows, envId }: { rows: WorkloadRow[]; envId: string }) {
  const [view, setView] = usePref<View>("forge.env.view", decodeView);
  const bad = rows.filter((r) => ["failed", "degraded"].includes(svcStatus(r.s)));
  return (
    <>
      <div className="row mb">
        <div className="seg" role="group" aria-label="View">
          <button type="button" className={view === "cards" ? "on" : ""} aria-pressed={view === "cards"} onClick={() => setView("cards")}>
            <LayoutGrid className="i" />
            Cards
          </button>
          <button type="button" className={view === "table" ? "on" : ""} aria-pressed={view === "table"} onClick={() => setView("table")}>
            <Rows3 className="i" />
            Table
          </button>
        </div>
      </div>
      {view === "table" ? (
        <ServicesTable rows={rows} nest="flat" storageKey="env-services" empty={<FEmpty icon={<Box className="i" />} title="No services yet" action={<Link to="/services/new" search={{ environment: envId }} className="btn sm pri">Add a service</Link>} />} />
      ) : (
        <>
          {bad.length > 0 && (
            <div className="mb">
              <Card title={<h2>Needs attention <span className="badge b-warn">{bad.length}</span></h2>}>
                <div className="col" style={{ gap: 8 }}>
                  {bad.map((r) => (
                    <Hint key={r.s.id} tone={svcStatus(r.s) === "failed" ? "bad" : "warn"}>
                      <div className="row wrap">
                        <span className="grow">
                          <b>{r.s.name}</b> is {svcStatus(r.s)}
                          {r.s.placements.find((p) => p.instance.last_error)?.instance.last_error ? `: ${r.s.placements.find((p) => p.instance.last_error)?.instance.last_error}` : "."}
                        </span>
                        <Link to="/services/$serviceId" params={{ serviceId: r.s.id }} search={{ tab: "deployments" }} className="btn sm">
                          Deployments
                        </Link>
                        <Link to="/services/$serviceId" params={{ serviceId: r.s.id }} className="btn sm pri">
                          Open
                        </Link>
                      </div>
                    </Hint>
                  ))}
                </div>
              </Card>
            </div>
          )}
          <div className="grid gauto">
            {rows.map((r) => (
              <ServiceCard key={r.s.id} row={r} />
            ))}
            <AddServiceCard environmentId={envId} />
          </div>
        </>
      )}
    </>
  );
}

function EnvDeploys({ envId }: { envId: string }) {
  const feed = useDeploymentFeed({ environment: envId, limit: 50 });
  if (feed.isLoading) return <Skeleton rows={4} />;
  if (feed.isError) return <Hint tone="bad">The deployments feed could not be loaded: {errorText(feed.error)}</Hint>;
  return (
    <Card>
      <DeployTimeline rows={feed.data ?? []} empty="No deployments in this environment yet" />
    </Card>
  );
}

function EnvSettings({ env, serviceCount, clusterName, projectName, onDeleted }: { env: Env; serviceCount: number; clusterName?: string; projectName: string; onDeleted: () => void }) {
  const update = useUpdateEnvironment();
  const toast = useToast();
  const [dialog, setDialog] = useState<"move" | "rename" | "project" | "delete" | null>(null);
  const [pending, setPending] = useState<"protected" | null>(null);
  const patch = (field: "protected", value: boolean) => {
    setPending(field);
    update.mutate(
      { id: env.id, [field]: value },
      {
        onSuccess: () => toast(value ? `${env.name} is protected` : `${env.name} is no longer protected`),
        onError: (e) => toast(errorText(e), "error"),
        onSettled: () => setPending(null),
      },
    );
  };
  return (
    <div className="split">
      <div className="col" style={{ gap: 14 }}>
        <Card title="Environment">
          <div className="setrow">
            <div className="grow">
              <b>Name</b>
              <p className="mono">{env.name}</p>
            </div>
            <button type="button" className="btn sm" onClick={() => setDialog("rename")}>
              Rename
            </button>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Target cluster</b>
              <p>{clusterName ?? "None"} · moving keeps running instances; nothing is redeployed.</p>
            </div>
            <button type="button" className="btn sm" onClick={() => setDialog("move")}>
              Move…
            </button>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Project</b>
              <p>{projectName}</p>
            </div>
            <button type="button" className="btn sm" onClick={() => setDialog("project")}>
              Change…
            </button>
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Protected</b>
              <p>Marks it as production. Turning it off asks for MFA.</p>
            </div>
            {pending === "protected" && <Loader2 className="i animate-spin" />}
            <Toggle on={env.protected} onChange={(v) => patch("protected", v)} label="Protected" disabled={pending !== null} />
          </div>
          <div className="setrow">
            <div className="grow">
              <b>Tags</b>
              <p>
                Free-text labels such as <span className="mono">tier:web</span>; any tag can be used as a filter.
              </p>
            </div>
            <TagEditor kind="environment" id={env.id} />
          </div>
        </Card>
      </div>
      <div className="col" style={{ gap: 14 }}>
        <Card title="Routes">
          <p className="sm muted" style={{ margin: 0 }}>
            Domains and ingress routes of these services are managed on the Ingress page.
          </p>
          <Link to="/ingress" search={env.cluster_id ? { cluster: env.cluster_id } : {}} className="btn sm mt">
            <Globe className="i" />
            Open Ingress
          </Link>
        </Card>
        <Card title="Danger zone">
          <div className="setrow">
            <div className="grow">
              <b>Delete environment</b>
              <p>{serviceCount ? `It still has ${serviceCount} service${serviceCount === 1 ? "" : "s"}; delete or move them first.` : "Removes it from its cluster and project."}</p>
            </div>
            <span title={serviceCount ? "Delete or move its services first" : undefined}>
              <button type="button" className="btn sm danger" disabled={serviceCount > 0} onClick={() => setDialog("delete")}>
                Delete
              </button>
            </span>
          </div>
        </Card>
      </div>
      {dialog === "move" && <MoveEnvironmentDrawer env={env} onClose={() => setDialog(null)} />}
      {dialog === "rename" && <RenameEnvironmentDrawer env={env} onClose={() => setDialog(null)} />}
      {dialog === "project" && <SetProjectDrawer env={env} onClose={() => setDialog(null)} />}
      {dialog === "delete" && <DeleteEnvironmentConfirm env={env} serviceCount={serviceCount} onClose={() => setDialog(null)} onDeleted={onDeleted} />}
    </div>
  );
}

const ACTION_TONE = { create: "ok", update: "acc", move: "warn", remove: "bad", unchanged: "" } as const;

/** Promote: pick the source, see the plan (dry run), then apply it as a services-file job. */
function PromoteDrawer({ target, targetId, sources, onClose }: { target: string; targetId: string; sources: { id: string; name: string }[]; onClose: () => void }) {
  const promote = usePromoteEnvironment();
  const toast = useToast();
  const [state, setState] = useState<{ from: string; plan: PromoteResult | null; err: string; step: "plan" | "apply" | null }>({ from: sources[0]?.id ?? "", plan: null, err: "", step: null });
  const source = sources.find((s) => s.id === state.from);
  const run = (dry: boolean) => {
    // Remember which source this request is for: an answer that lands after the
    // selector moved on is dropped instead of showing the old source's plan.
    const from = state.from;
    setState((s) => ({ ...s, err: "", step: dry ? "plan" : "apply" }));
    promote.mutate(
      { id: targetId, from, dry_run: dry },
      {
        onSuccess: (r) => {
          if (dry) return setState((s) => (s.from === from ? { ...s, plan: r, step: null } : s));
          toast(`Promoting ${sources.find((x) => x.id === from)?.name ?? "the source"} → ${target}${r.job_id ? ` (job ${shortId(r.job_id)})` : ""}`);
          onClose();
        },
        onError: (e) => setState((s) => (s.from === from ? { ...s, err: errorText(e), step: null } : s)),
      },
    );
  };
  const changes = (state.plan?.plan.changes ?? []).filter((c) => c.action !== "unchanged");
  return (
    <Drawer
      open
      onOpenChange={(o) => !o && onClose()}
      title={`Promote into ${target}`}
      sub="Copies another environment's service definitions onto this one."
      footer={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="btn" disabled={!state.from || state.step !== null} onClick={() => run(true)}>
            {state.step === "plan" && <Loader2 className="i animate-spin" />}
            Preview changes
          </button>
          <span title={state.plan ? undefined : "Preview the changes first"} className="inline-flex">
            <button type="button" className="btn pri" disabled={!state.plan || !changes.length || state.step !== null} onClick={() => run(false)}>
              {state.step === "apply" && <Loader2 className="i animate-spin" />}
              Promote
            </button>
          </span>
        </>
      }
    >
      <div className="field">
        <label>From</label>
        <Select aria-label="Promote from" value={state.from} disabled={state.step !== null} title={state.step !== null ? "Wait for the current request to finish" : undefined} onChange={(e) => setState({ from: e.target.value, plan: null, err: "", step: null })}>
          {sources.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </Select>
      </div>
      <div className="field">
        <span className="flabel">What happens</span>
        <ol className="sm muted" style={{ margin: 0, paddingLeft: 18 }}>
          <li>Forge compares {source?.name ?? "the source"}'s services file with {target}'s.</li>
          <li>New services are created, changed ones updated; services only in {target} stay.</li>
          <li>The changes run as one services-file job; changed services redeploy as rolling updates.</li>
        </ol>
      </div>
      {state.err && <Hint tone="bad">{state.err}</Hint>}
      {state.plan &&
        (changes.length ? (
          <Card title={`${changes.length} change${changes.length === 1 ? "" : "s"}`} flush>
            <table className="t dense">
              <tbody>
                {changes.map((c) => (
                  <tr key={c.service}>
                    <td data-label="Service" className="nm">
                      {c.service}
                    </td>
                    <td data-label="Action">
                      <Pill tone={ACTION_TONE[c.action]}>{c.action}</Pill>
                    </td>
                    <td data-label="Fields" className="sm muted">
                      {c.fields.join(", ") || "—"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Card>
        ) : (
          <Hint>{target} already matches {source?.name}: nothing to promote.</Hint>
        ))}
    </Drawer>
  );
}
