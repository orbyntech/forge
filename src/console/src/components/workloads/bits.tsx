// Small pieces the workload pages share (design/plans/mockups: projects,
// project, environment, services): project tiles, kind and mode badges, the
// service status word, KPI illustrations, the shared service table and the
// deployments timeline.
import { Link, useNavigate } from "@tanstack/react-router";
import { Box, ChevronRight, Clock, Layers, Loader2, Lock, Plus, Rocket, Server as ServerIcon, Ship, Workflow } from "lucide-react";
import { useState, type CSSProperties, type ReactNode } from "react";

import type { WorkloadRow } from "../../api/explorer";
import { usePrincipals } from "../../api/principals";
import type { Cluster } from "../../api/types";
import { DEPLOY_SOURCE_LABEL, feedDeployActive, projectColor, type FeedDeployment } from "../../api/workloads";
import type { TreeEnv, TreeService } from "../../lib/explorerTree";
import { ago, time } from "../../lib/format";
import { FeedDeploymentDrawer } from "../deploy/FeedDeploymentDrawer";
import { PrincipalName } from "../PrincipalName";
import { DataTable, type Column, type GroupLevel } from "../ui/datatable";
import { FEmpty, Pill, StatusBadge, type FTone } from "../ui/forge";

/** A project's letter tile in its colour. */
export function ProjectTile({ project, letter, className = "" }: { project: { name?: string; color?: string | null } | null | undefined; letter?: string; className?: string }) {
  const name = project?.name ?? "?";
  return (
    <span className={`tile ${className}`} style={{ "--c": projectColor(project) } as CSSProperties} aria-hidden>
      {(letter ?? name[0] ?? "?").toUpperCase()}
    </span>
  );
}

const KIND: Record<string, { label: string; tone: FTone; icon: ReactNode }> = {
  container: { label: "Container", tone: "acc", icon: <Box className="i" /> },
  systemd: { label: "Linux daemon", tone: "teal", icon: <Workflow className="i" /> },
  "compose-service": { label: "Compose stack", tone: "vio", icon: <Layers className="i" /> },
};

/** The kind label of a runtime (`systemd` → Linux daemon). */
const kindLabel = (runtime: string) => KIND[runtime]?.label ?? runtime;

/** Kind chip: Container, Linux daemon or Compose stack. */
export function KindBadge({ runtime }: { runtime: string }) {
  const k = KIND[runtime];
  return (
    <Pill tone={k?.tone ?? ""}>
      {k?.icon ?? <Box className="i" />}
      {k?.label ?? runtime}
    </Pill>
  );
}

/** Native or Swarm, as the cluster's mode decides. */
export function ModeBadge({ cluster }: { cluster: Pick<Cluster, "mode"> | null | undefined }) {
  if (!cluster) return null;
  return cluster.mode === "swarm" ? (
    <Pill tone="acc" title="Docker Swarm schedules the replicas">
      <Ship className="i" />
      Swarm
    </Pill>
  ) : (
    <Pill tone="teal" title="Forge places each service on the nodes you choose">
      <ServerIcon className="i" />
      Native
    </Pill>
  );
}

/** Who places replicas in a cluster. */
export const schedulerOf = (c: Pick<Cluster, "mode"> | null | undefined) => (c?.mode === "swarm" ? "Docker Swarm scheduler" : "Forge scheduler");

/** One status word for a service: rollout first (deploying, failed), then how its active nodes run. */
export function svcStatus(s: TreeService): string {
  if (s.rollout === "deploying") return "deploying";
  if (s.rollout === "failed") return "failed";
  switch (s.health) {
    case "ok":
      return "running";
    case "warn":
      return "degraded";
    case "bad":
      return "failed";
    case "stopped":
      return "stopped";
    default:
      return s.swarm ? "swarm" : s.placements.length ? "unknown" : "not placed";
  }
}

/** Running and wanted replicas: active placements (Swarm: the configured replicas). */
export function replicasOf(s: TreeService): [number, number] {
  if (s.swarm) {
    const want = s.service.spec?.swarm?.replicas ?? 1;
    return [s.health === "ok" ? want : 0, want];
  }
  const active = s.placements.filter((p) => p.instance.role === "active");
  return [active.filter((p) => p.health === "ok").length, active.length];
}

const needsAttention = (s: TreeService) => ["failed", "degraded"].includes(svcStatus(s));

/** A segmented bar with a legend: how a total breaks down. */
export function SegBar({ parts }: { parts: { label: string; value: number; color: string }[] }) {
  const shown = parts.filter((p) => p.value > 0);
  return (
    <div className="kv-seg" aria-hidden>
      <div className="sb">
        {shown.length ? shown.map((p) => <i key={p.label} style={{ flex: p.value, background: p.color }} />) : <i style={{ flex: 1, background: "var(--color-line)" }} />}
      </div>
      <div className="lg">
        {parts.map((p) => (
          <span key={p.label}>
            <b style={{ background: p.color }} />
            {p.label} {p.value}
          </span>
        ))}
      </div>
    </div>
  );
}

/** Bars with a per-bar colour and a tooltip each, plus a caption naming what they show. */
export function MiniBars({ bars, cap }: { bars: { value: number; color: string; tip: string }[]; cap: string }) {
  const mx = Math.max(1, ...bars.map((b) => b.value));
  return (
    <div className="mc mc-bar">
      <div className="mc-plot">
        <div className="kv-bars">
          {bars.map((b, i) => (
            <i key={i} title={b.tip} style={{ height: `${Math.max(6, (b.value / mx) * 100)}%`, background: b.color }} />
          ))}
        </div>
      </div>
      <div className="mc-cap">{cap}</div>
    </div>
  );
}

/** Where a service runs: node chips (native) or "Swarm × n". */
function Placement({ s }: { s: TreeService }) {
  if (s.swarm) return <span className="muted sm">Swarm × {s.service.spec?.swarm?.replicas ?? 1}</span>;
  if (!s.placements.length) return <span className="faint sm">—</span>;
  return (
    <span className="row wrap" style={{ gap: 4 }}>
      {s.placements.map((p) => (
        <Link key={p.key} to="/nodes/$nodeId" params={{ nodeId: p.serverId }} className="badge b-line" title={`${p.nodeName} · ${p.instance.role} · ${p.live.label}`}>
          {p.nodeName}
          {p.instance.role === "standby" && <span className="faint">standby</span>}
        </Link>
      ))}
    </span>
  );
}

const envPath = (r: WorkloadRow) => `${r.project.name} / ${r.env.name}`;

/** The shared service table, nested Project › Environment (or by environment, or flat). */
export function ServicesTable({
  rows,
  nest = "project",
  showEnv = false,
  actions,
  loading,
  error,
  empty,
  storageKey,
  deployed,
}: {
  rows: WorkloadRow[];
  /** `project`: Project › Environment; `env`: environment only; `flat`: no groups. */
  nest?: "project" | "env" | "flat";
  /** Adds a Project / environment column (flat lists across environments). */
  showEnv?: boolean;
  actions?: ReactNode;
  loading?: boolean;
  error?: unknown;
  empty?: ReactNode;
  storageKey?: string;
  /** The latest deploy per service id (from the deployments feed): shows a Deployed column instead of Updated. `error` set when the feed failed. */
  deployed?: { latest: ReadonlyMap<string, FeedDeployment>; error?: boolean };
}) {
  const navigate = useNavigate();
  const who = usePrincipals();
  const columns: Column<WorkloadRow>[] = [
    {
      id: "name",
      header: "Service",
      sort: (r) => r.s.name,
      cell: (r) => (
        <div className="row" style={{ minWidth: 0 }}>
          <ProjectTile project={r.project} letter={r.s.name[0]} />
          <div style={{ minWidth: 0 }}>
            <Link to="/services/$serviceId" params={{ serviceId: r.s.id }} className="nm">
              {r.s.name}
            </Link>
            <div className="xs faint mono trunc" style={{ maxWidth: 260 }} title={r.s.service.spec?.image || r.s.service.spec?.command || ""}>
              {r.s.service.spec?.image || r.s.service.spec?.command || "—"}
            </div>
          </div>
        </div>
      ),
    },
    ...(showEnv
      ? [
          {
            id: "env",
            header: "Project / env",
            // The Project › Environment groups already say where a row sits; turn it on in View for the flat layout.
            hidden: nest !== "flat",
            sort: envPath,
            cell: (r: WorkloadRow) => (
              <Link to="/projects/$projectId/env/$envId" params={{ projectId: r.project.id ?? "unassigned", envId: r.env.id }} className="muted">
                {envPath(r)}
              </Link>
            ),
          },
        ]
      : []),
    { id: "kind", header: "Type", sort: (r) => r.s.runtime, cell: (r) => <KindBadge runtime={r.s.runtime} /> },
    { id: "status", header: "Status", sort: (r) => svcStatus(r.s), cell: (r) => <StatusBadge status={svcStatus(r.s)} /> },
    {
      id: "replicas",
      header: "Replicas",
      right: true,
      sort: (r) => replicasOf(r.s)[1],
      cell: (r) => {
        const [run, want] = replicasOf(r.s);
        return (
          <span className="mono">
            <b className={run < want ? "text-warn" : undefined}>{run}</b>
            <span className="faint">/{want}</span>
          </span>
        );
      },
    },
    { id: "placement", header: "Placement", cell: (r) => <Placement s={r.s} /> },
    ...(deployed
      ? [
          {
            id: "deployed",
            header: "Deployed",
            sort: (r: WorkloadRow) => -(deployed.latest.get(r.s.id)?.created_at ?? 0),
            cell: (r: WorkloadRow) => {
              const d = deployed.latest.get(r.s.id);
              if (!d) return <span className="faint sm" title={deployed.error ? "Deploy history unavailable" : "No release deploy recorded (or older than the latest 200)"}>—</span>;
              return (
                <span className={`sm ${deployTone(d.status) === "bad" ? "text-bad" : "muted"}`} title={[time(d.created_at), d.status.replace(/_/g, " "), d.release && `release ${d.release}`, d.principal && `by ${who(d.principal).name}`].filter(Boolean).join(" · ")}>
                  {ago(d.created_at)}
                </span>
              );
            },
          },
        ]
      : []),
    {
      id: "updated",
      header: "Updated",
      label: "Updated (definition)",
      // With a Deployed column, the definition's last change is one click away in View.
      hidden: !!deployed,
      sort: (r) => -(r.s.service.updated_at ?? 0),
      cell: (r) => (
        <span className="muted sm" title={time(r.s.service.updated_at)}>
          {ago(r.s.service.updated_at)}
        </span>
      ),
    },
    {
      id: "open",
      header: "",
      label: "Open",
      width: "40px",
      right: true,
      cell: (r) => (
        <Link to="/services/$serviceId" params={{ serviceId: r.s.id }} className="btn sm ghost" aria-label={`Open ${r.s.name}`}>
          <ChevronRight className="i" />
        </Link>
      ),
    },
  ];
  const envLevel: GroupLevel<WorkloadRow> = {
    label: "Environment",
    get: (r) => (nest === "env" ? r.env.name : `${r.project.name}\u0001${r.env.name}`),
    render: (_k, m) => (
      <>
        <Layers className="i" />
        <span>{m[0]?.env.name ?? "—"}</span>
        {m[0]?.env.protected && <Lock className="i faint" aria-label="protected" />}
      </>
    ),
    aside: (_k, m) => (
      <>
        <ModeBadge cluster={m[0]?.cluster} />
        {m[0]?.cluster && <span className="xs faint">{m[0].cluster.name}</span>}
      </>
    ),
  };
  const groupBy: GroupLevel<WorkloadRow>[] | undefined =
    nest === "flat"
      ? undefined
      : nest === "env"
        ? [envLevel]
        : [
            {
              label: "Project",
              get: (r) => r.project.name,
              render: (k, m) => (
                <>
                  <ProjectTile project={m[0]?.project} />
                  <span>{k}</span>
                </>
              ),
              aside: (_k, m) => {
                const bad = m.filter((r) => needsAttention(r.s)).length;
                return bad ? <StatusBadge status="failed" label={`${bad} need attention`} /> : <StatusBadge status="healthy" label="all healthy" />;
              },
            },
            envLevel,
          ];
  return (
    <DataTable
      rows={rows}
      rowKey={(r) => r.s.id}
      columns={columns}
      noun="services"
      placeholder="Search services, images, environments…"
      text={(r) => `${r.s.name} ${r.s.service.spec?.image ?? ""} ${envPath(r)} ${r.s.placements.map((p) => p.nodeName).join(" ")}`}
      quick={{ get: (r) => svcStatus(r.s) }}
      facets={[
        { label: "Type", get: (r) => kindLabel(r.s.runtime) },
        { label: "Project", get: (r) => r.project.name },
        { label: "Environment", get: (r) => r.env.name },
        { label: "Cluster", get: (r) => r.cluster?.name ?? "— none" },
      ]}
      groupBy={groupBy}
      onRow={(r) => void navigate({ to: "/services/$serviceId", params: { serviceId: r.s.id } })}
      actions={actions}
      loading={loading}
      error={error}
      empty={empty}
      storageKey={storageKey}
      sort="status"
    />
  );
}

/** A service as a card (environment page): kind, nodes, replicas, last change. */
export function ServiceCard({ row }: { row: WorkloadRow }) {
  const { s } = row;
  const [run, want] = replicasOf(s);
  const status = svcStatus(s);
  return (
    <Link to="/services/$serviceId" params={{ serviceId: s.id }} className="card click svc" style={{ textDecoration: "none" }}>
      <div className="top2">
        <ProjectTile project={row.project} letter={s.name[0]} />
        <div className="grow" style={{ minWidth: 0 }}>
          <b className="trunc" style={{ display: "block" }} title={s.name}>
            {s.name}
          </b>
          <div className="xs faint mono trunc" title={s.service.spec?.image ?? ""}>
            {s.service.spec?.image || s.service.spec?.command || "—"}
          </div>
        </div>
        <StatusBadge status={status} />
      </div>
      <div className="row wrap">
        <KindBadge runtime={s.runtime} />
      </div>
      <div className="meta">
        <span title="Running / wanted replicas">
          <Layers />
          {run}/{want}
        </span>
        <span className="trunc" style={{ maxWidth: 200 }} title={s.placements.map((p) => p.nodeName).join(", ")}>
          <ServerIcon />
          {s.swarm ? "Swarm" : s.placements.map((p) => p.nodeName).join(", ") || "no nodes"}
        </span>
        <span title={time(s.service.updated_at)}>
          <Clock />
          {ago(s.service.updated_at)}
        </span>
      </div>
    </Link>
  );
}

/** The dashed "Add a service" card. */
export function AddServiceCard({ environmentId, label = "Add a service" }: { environmentId?: string; label?: string }) {
  return (
    <Link to="/services/new" search={{ environment: environmentId }} className="card click empty" style={{ borderStyle: "dashed", display: "grid", placeItems: "center" }}>
      <Plus className="i" />
      <div>{label}</div>
    </Link>
  );
}

const deployTone = (status: string) => (["succeeded", "success"].includes(status) ? "ok" : ["failed", "aborted"].includes(status) ? "bad" : status === "rolled_back" ? "warn" : "");

/** Deployments as a timeline: target, where, status, trigger, release, who and when. A name opens the deploy's live view. */
export function DeployTimeline({ rows, envName, single, empty = "No deployments yet." }: { rows: FeedDeployment[]; envName?: (id: string) => string | undefined; /** Every row is of the same service: name the trigger or release instead. */ single?: boolean; empty?: string }) {
  const [open, setOpen] = useState<FeedDeployment>();
  if (!rows.length) return <FEmpty icon={<Rocket className="i" />} title={empty} />;
  return (
    <div className="timeline">
      {rows.map((d) => (
        <div key={d.id} className={`ev2 ${deployTone(d.status)}`}>
          <div className="row wrap">
            <button type="button" className="linkbtn" style={{ fontSize: "inherit" }} onClick={() => setOpen(d)} title={`Open the deploy of ${d.target_name}`}>
              <b>{single ? (d.release ? `Release ${d.release}` : `${DEPLOY_SOURCE_LABEL[d.source]} deploy`) : d.stack_id ? `stack ${d.target_name}` : d.target_name}</b>
            </button>
            {envName?.(d.environment_id) && <span className="faint sm">{envName(d.environment_id)}</span>}
            <span className="grow" />
            {feedDeployActive(d) && <Loader2 className="i animate-spin" aria-label="In progress" />}
            <StatusBadge status={d.status} />
          </div>
          <div className="sm muted">
            {!single && DEPLOY_SOURCE_LABEL[d.source]}
            {!single && (d.release ? <span className="mono"> · release {d.release}</span> : d.source === "release" ? " · no release" : "")}
            {d.principal && (
              <>
                {single ? "by " : " · by "}
                <PrincipalName value={d.principal} />
              </>
            )}
            {(!single || d.principal) && " · "}
            <span title={time(d.created_at)}>{ago(d.created_at)}</span>
            {d.finished_at && d.finished_at >= d.created_at && <> · took {Math.max(1, Math.round((d.finished_at - d.created_at) / 1000))}s</>}
          </div>
        </div>
      ))}
      {open && <FeedDeploymentDrawer row={rows.find((r) => r.id === open.id) ?? open} onClose={() => setOpen(undefined)} />}
    </div>
  );
}

/** An on/off switch in the mockup style (`.switch`), labelled for screen readers. */
export function Toggle({ on, onChange, label, disabled, title }: { on: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean; title?: string }) {
  return <button type="button" role="switch" aria-checked={on} aria-label={label} title={title} disabled={disabled} className={`switch ${on ? "on" : ""}`} style={disabled ? { opacity: 0.55, cursor: "not-allowed" } : undefined} onClick={() => onChange(!on)} />;
}

/** Environments of a project as cards: mode, cluster, scheduler and each service with its replicas. */
export function EnvCard({ env, projectId, cluster }: { env: TreeEnv; projectId: string; cluster: Cluster | undefined }) {
  return (
    <Link to="/projects/$projectId/env/$envId" params={{ projectId, envId: env.id }} className="card click" style={{ color: "inherit", textDecoration: "none" }}>
      <div className="hd">
        <b className="row">
          {env.name}
          {env.protected && <Lock className="i faint" aria-label="protected" />}
        </b>
        <div className="r">
          <ModeBadge cluster={cluster} />
        </div>
      </div>
      <div className="bd">
        <div className="xs faint mb">{cluster ? `on ${cluster.name} · ${schedulerOf(cluster)}` : "No cluster"}</div>
        <div className="col" style={{ gap: 6 }}>
          {env.services.length ? (
            env.services.map((x) => {
              const [run, want] = replicasOf(x);
              return (
                <div key={x.id} className="row sm">
                  <span className="grow trunc" title={x.name}>
                    {x.name}
                  </span>
                  <span className="faint xs mono">
                    {run}/{want}
                  </span>
                  <StatusBadge status={svcStatus(x)} />
                </div>
              );
            })
          ) : (
            <span className="muted sm">No services yet</span>
          )}
        </div>
      </div>
    </Link>
  );
}
