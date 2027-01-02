// Node › Services (design/plans/mockups/node.html#services): every service with
// a placement on this node, as the shared redesign table nested Project ›
// Environment. Status, CPU/memory and the actions are for this node.
import { Link } from "@tanstack/react-router";
import { Cpu, Layers, MemoryStick, Play, Plus, RotateCw, ScrollText, Square } from "lucide-react";
import { useState } from "react";

import { useWorkloads, type WorkloadRow } from "../../../api/explorer";
import { nodeBrowseHost, useLocalNames, useMe, useNodeContainers, useServiceAction, type ServiceAction } from "../../../api/hooks";
import { useSites } from "../../../api/ingress";
import { useNodeRuntime } from "../../../api/containerRuntime";
import type { PublishedPort, Server, Service } from "../../../api/types";
import { useTerminals } from "../../../app/terminals";
import { errorText, useToast } from "../../../app/toast";
import { liveState } from "../../InstanceState";
import { isStackService } from "../../stacks/StackBadge";
import { Confirm, RowMenu, ago, bytes, time, type RowAction } from "../../ui";
import { DataTable, type Column } from "../../ui/datatable";
import { FEmpty, StatusBadge, type FTone } from "../../ui/forge";
import { KindBadge, ModeBadge, ProjectTile } from "../../workloads/bits";
import { replicasOf } from "../../workloads/status";
import { busyStatus } from "../../../lib/pods";
import { Runtime, useContainerNames } from "./ContainerRuntime";
import { useSeen } from "./hooks/useSeen";
import { Busy, HealthCell, runStatus } from "./ServiceStatus";
import { DEPLOYERS, kindOf, type Ctx, type Pending, type Row } from "./types";

/** A workload row with its placement on this node, as the node's actions need it. */
interface NodeRow {
  w: WorkloadRow;
  r: Row;
}

const TONE: Record<string, FTone> = { ok: "ok", warn: "warn", bad: "bad", muted: "" };

/** CPU and memory of the service's containers on this node, from the node's one batched runtime call. */
function Usage({ r, ctx }: { r: Row; ctx: Ctx }) {
  const names = useContainerNames(r, ctx.node, ctx.containers);
  const stats = names.map((n) => ctx.runtime.get(n)).filter((x) => x?.running);
  const cpu = stats.reduce<number | undefined>((a, s) => (s?.cpu_percent !== undefined ? (a ?? 0) + s.cpu_percent : a), undefined);
  const mem = stats.reduce<number | undefined>((a, s) => (s?.memory_bytes !== undefined ? (a ?? 0) + s.memory_bytes : a), undefined);
  if (cpu === undefined && mem === undefined)
    return (
      <span className="faint" title={r.kind === "system" ? "Linux daemons report no per-service CPU or memory" : "No running container reported yet"}>
        —
      </span>
    );
  return (
    <span className="row mono sm" style={{ gap: 8 }}>
      <span className="row" style={{ gap: 3 }} title="CPU">
        <Cpu className="i faint" aria-hidden />
        {cpu !== undefined ? `${cpu.toFixed(1)}%` : "—"}
      </span>
      <span className="row" style={{ gap: 3 }} title="Memory">
        <MemoryStick className="i faint" aria-hidden />
        {mem !== undefined ? bytes(mem) : "—"}
      </span>
    </span>
  );
}

/** Every service instance placed on this node, with its state, usage and actions here. */
export function NodeServices({ node }: { node: Server }) {
  const w = useWorkloads();
  const bindings = useMe().data?.bindings;
  const canDeploy = (Array.isArray(bindings) ? bindings : []).some((b) => DEPLOYERS.includes(b.role));
  const act = useServiceAction();
  const toast = useToast();
  const terminals = useTerminals();
  const [busy, setBusy] = useState<string>();
  const [confirm, setConfirm] = useState<Pending>();
  const containers = useNodeContainers([node.id]).get(node.id);
  const localNames = useLocalNames().data;
  const sitesQ = useSites();
  const sites = Array.isArray(sitesQ.data) ? sitesQ.data : [];
  const name = node.display_name ?? node.hostname;

  // Published ports per `<environment>/<service>` on this node, from the local-names table.
  const names = new Map<string, PublishedPort[]>();
  for (const n of Array.isArray(localNames?.names) ? localNames.names : []) if (n?.kind === "service" && n.server_id === node.id && n.app) names.set(n.app, Array.isArray(n.ports) ? n.ports : []);

  const rows: NodeRow[] = w.rows.flatMap((wr) => {
    const p = wr.s.placements.find((x) => x.serverId === node.id);
    if (!p) return [];
    const env = w.environments.find((e) => e.id === wr.env.id);
    return [{ w: wr, r: { app: wr.s.service, inst: p.instance, env, cluster: wr.cluster, kind: kindOf(wr.s.service) } }];
  });

  const run = (a: Service, action: ServiceAction) => {
    setBusy(`${a.id}:${action}`);
    act.mutate(
      { id: a.id, server: node.id, action },
      {
        onSuccess: (r) => (r.status === "failed" ? toast(r.error ?? `${action} failed`, "error") : toast(`${action} ${r.status === "running" ? "started" : "done"}: ${a.name}`)),
        onError: (e) => toast(errorText(e), "error"),
        onSettled: () => setBusy(undefined),
      },
    );
  };

  const offline = node.status !== "online";
  const actionsFor = ({ app: a, inst: i }: Row): RowAction[] => {
    const jobBusy = busyStatus(i.status);
    const why = !canDeploy
      ? "Needs the deploy permission on this environment"
      : isStackService(a)
        ? "Managed by its compose stack; act on the stack"
        : offline
          ? `The node's agent is ${node.status}`
          : i.status === "pending"
            ? "Not deployed to this node yet"
            : jobBusy
              ? `Wait: ${i.status}`
              : busy
                ? "Another action is running"
                : undefined;
    const live = liveState(i, node).kind;
    return [
      {
        label: "Logs",
        icon: ScrollText,
        tone: "accent",
        disabled: i.status === "pending",
        hint: i.status === "pending" ? "Not deployed to this node yet" : undefined,
        onSelect: () => terminals.openLogs({ source: "service", appId: a.id, serverId: node.id, name: a.name, node: name }),
      },
      { label: "Start", icon: Play, tone: "ok", disabled: !!why || live === "running", hint: why ?? (live === "running" ? "Already running on this node" : undefined), onSelect: () => run(a, "start") },
      { label: "Restart", icon: RotateCw, tone: "warn", disabled: !!why, hint: why, onSelect: () => setConfirm({ app: a, action: "restart" }) },
      { label: "Stop", icon: Square, tone: "bad", disabled: !!why || live === "stopped", hint: why ?? (live === "stopped" ? "Already stopped on this node" : undefined), onSelect: () => setConfirm({ app: a, action: "stop" }) },
    ];
  };

  const mesh = (Array.isArray(localNames?.names) ? localNames.names : []).find((n) => n?.kind === "node" && n.server_id === node.id)?.mesh_address;
  // One batched runtime call for the node's running containers, only while the table is on screen.
  const [ref, , onScreen] = useSeen<HTMLDivElement>();
  const running = (Array.isArray(containers) ? containers : []).filter((c) => c.state === "running").map((c) => c.name);
  const runtime = useNodeRuntime(node.id, running, onScreen);
  const ctx: Ctx = { node, host: nodeBrowseHost(node), mesh, sites, containers, names, canDeploy, busy, actionsFor, runtime };

  const columns: Column<NodeRow>[] = [
    {
      id: "name",
      header: "Service",
      sort: (x) => x.w.s.name,
      cell: (x) => (
        <div className="row" style={{ minWidth: 0 }}>
          <ProjectTile project={x.w.project} letter={x.w.s.name[0]} />
          <div style={{ minWidth: 0 }}>
            <Link to="/services/$serviceId" params={{ serviceId: x.w.s.id }} className="nm">
              {x.w.s.name}
            </Link>
            <div className="xs faint mono trunc" style={{ maxWidth: 260 }} title={x.r.app.spec?.image || x.r.app.spec?.command || ""}>
              {x.r.app.spec?.image || x.r.app.spec?.command || "—"}
            </div>
          </div>
        </div>
      ),
    },
    { id: "kind", header: "Type", sort: (x) => x.w.s.runtime, cell: (x) => <KindBadge runtime={x.w.s.runtime} /> },
    {
      id: "status",
      header: "Status",
      label: "Status here",
      sort: (x) => runStatus(x.r.inst, node).label,
      cell: (x) => {
        const st = runStatus(x.r.inst, node);
        return (
          <span title={`On ${name}: ${st.why}`}>
            <StatusBadge status={st.label} tone={TONE[st.tone] ?? ""} />
          </span>
        );
      },
    },
    {
      id: "replicas",
      header: "Replicas",
      right: true,
      sort: (x) => replicasOf(x.w.s)[1],
      cell: (x) => {
        const [up, want] = replicasOf(x.w.s);
        return (
          <span className="mono" title="Running / wanted replicas across all nodes">
            <b className={up < want ? "t-warn" : undefined}>{up}</b>
            <span className="faint">/{want}</span>
          </span>
        );
      },
    },
    {
      id: "placement",
      header: "Placement",
      cell: (x) => (
        <span className="row wrap" style={{ gap: 4 }}>
          {x.w.s.placements.map((p) =>
            p.serverId === node.id ? (
              <span key={p.key} className="badge b-acc" title={`This node · ${p.instance.role}`}>
                {p.nodeName}
              </span>
            ) : (
              <Link key={p.key} to="/nodes/$nodeId" params={{ nodeId: p.serverId }} className="badge b-line" title={`${p.nodeName} · ${p.instance.role} · ${p.live.label}`}>
                {p.nodeName}
              </Link>
            ),
          )}
        </span>
      ),
    },
    { id: "usage", header: "CPU / mem", cell: (x) => <Usage r={x.r} ctx={ctx} /> },
    {
      id: "deployed",
      header: "Deployed",
      sort: (x) => -(x.r.inst.updated_at ?? 0),
      cell: (x) => (
        <span className="muted sm" title={`${x.r.inst.status || "—"} · ${time(x.r.inst.updated_at)}${x.r.inst.deployed_release ? ` · release ${x.r.inst.deployed_release}` : ""}`}>
          {ago(x.r.inst.updated_at)}
        </span>
      ),
    },
    { id: "runtime", header: "Containers · ports", hidden: true, cell: (x) => <Runtime r={x.r} ctx={ctx} limit={3} /> },
    {
      id: "health",
      header: "Health",
      hidden: true,
      cell: (x) =>
        isStackService(x.r.app) ? (
          <span className="xs faint" title="Compose services have no Forge health checks">
            —
          </span>
        ) : (
          <HealthCell appId={x.r.app.id} node={node} />
        ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "56px",
      cell: (x) => (
        <span className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
          <Busy r={x.r} ctx={ctx} />
          <RowMenu actions={actionsFor(x.r)} label={`Actions for ${x.r.app.name}`} />
        </span>
      ),
    },
  ];

  return (
    <div ref={ref}>
      <DataTable
        rows={rows}
        rowKey={(x) => x.w.s.id}
        columns={columns}
        noun="services"
        placeholder="Search services, images, environments…"
        text={(x) => `${x.w.s.name} ${x.r.app.spec?.image ?? ""} ${x.w.project.name} ${x.w.env.name}`}
        quick={{ get: (x) => runStatus(x.r.inst, node).label, tone: (v) => (v === "running" ? "ok" : v === "failed" || v === "node offline" ? "bad" : v === "stopped" ? "warn" : "") }}
        facets={[
          { label: "Type", get: (x) => x.w.s.runtime },
          { label: "Project", get: (x) => x.w.project.name },
          { label: "Environment", get: (x) => x.w.env.name },
        ]}
        groupBy={[
          {
            label: "Project",
            get: (x) => x.w.project.name,
            render: (k, m) => (
              <>
                <ProjectTile project={m[0]?.w.project} />
                <span>{k}</span>
              </>
            ),
            aside: (_k, m) => {
              const bad = m.filter((x) => runStatus(x.r.inst, node).tone === "bad").length;
              return bad ? <StatusBadge status="failed" label={`${bad} need attention`} /> : <StatusBadge status="healthy" label="all healthy" />;
            },
          },
          {
            label: "Environment",
            get: (x) => `${x.w.project.name}\u0001${x.w.env.name}`,
            render: (_k, m) => (
              <>
                <Layers className="i" />
                <span>{m[0]?.w.env.name ?? "—"}</span>
              </>
            ),
            aside: (_k, m) => (
              <>
                <ModeBadge cluster={m[0]?.w.cluster} />
                {m[0]?.w.cluster && <span className="xs faint">{m[0].w.cluster.name}</span>}
              </>
            ),
          },
        ]}
        actions={
          <Link to="/services/new" search={{ cluster: node.cluster_id ?? undefined }} className="btn sm pri" aria-label="New service" title="New service">
            <Plus className="i" />
          </Link>
        }
        loading={w.isLoading}
        error={w.error}
        storageKey="node-services"
        sort="name"
        empty={
          <FEmpty icon={<Layers className="i" />} title="Nothing placed on this node" action={<Link to="/services" className="btn sm">Services</Link>}>
            Place a service on this node from its page under Services.
          </FEmpty>
        }
      />
      {confirm && (
        <Confirm
          open
          onOpenChange={(o) => !o && setConfirm(undefined)}
          title={`${confirm.action === "stop" ? "Stop" : "Restart"} ${confirm.app.name} on ${name}?`}
          body={
            confirm.action === "stop"
              ? "The service stops on this node until you start it again. Ingress endpoints that route to it here lose this upstream; other nodes keep serving."
              : "The service restarts on this node; expect a short interruption for requests routed here."
          }
          confirmLabel={confirm.action === "stop" ? "Stop" : "Restart"}
          onConfirm={() => {
            run(confirm.app, confirm.action);
            setConfirm(undefined);
          }}
        />
      )}
    </div>
  );
}
