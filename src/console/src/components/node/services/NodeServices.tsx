import { Link } from "@tanstack/react-router";
import {
  Container,
  Layers,
  Play,
  RotateCw,
  ScrollText,
  Square,
} from "lucide-react";
import { useState } from "react";

import {
  nodeBrowseHost,
  useAllEnvironments,
  useClusters,
  useLocalNames,
  useMe,
  useNodeContainers,
  useServiceAction,
  useServices,
  type ServiceAction,
} from "../../../api/hooks";
import { useSites } from "../../../api/ingress";
import type {
  Cluster,
  Environment,
  PublishedPort,
  Server,
  Service,
} from "../../../api/types";
import { useTerminals } from "../../../app/terminals";
import { errorText, useToast } from "../../../app/toast";
import { liveState } from "../../InstanceState";
import { isStackService } from "../../stacks/StackBadge";
import {
  Confirm,
  Empty,
  ErrorNote,
  Panel,
  type RowAction,
  SearchInput,
  Segmented,
  Skeleton,
  Table,
  ViewToggle,
  useRowMenu,
  useViewPref,
} from "../../ui";
import { useNodeRuntime } from "../../../api/containerRuntime";
import { useSeen } from "./hooks/useSeen";
import { ServiceCard } from "./ServiceCard";
import { GroupHeader } from "./ServiceGroup";
import { ServiceRow } from "./ServiceRow";
import { runStatus } from "./ServiceStatus";
import {
  DEPLOYERS,
  kindOf,
  type Ctx,
  type KindFilter,
  type Pending,
  type Row,
} from "./types";

/** Every service instance placed on this node, grouped by environment and stack, with its containers, ports and live state. */
export function NodeServices({ node }: { node: Server }) {
  const apps = useServices();
  const environments = useAllEnvironments().data ?? [];
  const clusters = useClusters().data ?? [];
  const bindings = useMe().data?.bindings;
  const canDeploy = (Array.isArray(bindings) ? bindings : []).some((b) =>
    DEPLOYERS.includes(b.role),
  );
  const act = useServiceAction();
  const toast = useToast();
  const rm = useRowMenu();
  const terminals = useTerminals();
  const [busy, setBusy] = useState<string>();
  const [confirm, setConfirm] = useState<Pending>();
  const [kind, setKind] = useState<KindFilter>("all");
  const [q, setQ] = useState("");
  const [view, setView] = useViewPref("forge.view.node-services");
  const [closed, setClosed] = useState<Set<string>>(() => new Set());
  const containers = useNodeContainers([node.id]).get(node.id);
  const localNames = useLocalNames().data;
  const sitesQ = useSites();
  const sites = Array.isArray(sitesQ.data) ? sitesQ.data : [];

  // Published ports per `<environment>/<service>` on this node, from the local-names table.
  const names = new Map<string, PublishedPort[]>();
  for (const n of Array.isArray(localNames?.names) ? localNames.names : [])
    if (n?.kind === "service" && n.server_id === node.id && n.app)
      names.set(n.app, Array.isArray(n.ports) ? n.ports : []);

  const all: Row[] = [];
  for (const a of Array.isArray(apps.data) ? apps.data : []) {
    const inst = (Array.isArray(a.instances) ? a.instances : []).find(
      (i) => i.server_id === node.id,
    );
    if (!inst) continue;
    const env = environments.find((n) => n.id === a.environment_id);
    all.push({
      app: a,
      inst,
      env,
      cluster: clusters.find((c) => c.id === env?.cluster_id),
      kind: kindOf(a),
    });
  }
  const needle = q.trim().toLowerCase();
  const rows = all
    .filter((r) => kind === "all" || r.kind === kind)
    .filter(
      (r) =>
        !needle ||
        [
          r.app.name,
          r.app.spec?.stack,
          r.env?.name,
          r.cluster?.name,
          r.app.runtime,
        ].some((s) => (s ?? "").toLowerCase().includes(needle)),
    )
    .sort((x, y) => x.app.name.localeCompare(y.app.name));

  // environment → project (stack or standalone)
  const groups = new Map<
    string,
    {
      env?: Environment;
      cluster?: Cluster;
      envId: string;
      projects: Map<string, Row[]>;
    }
  >();
  for (const r of rows) {
    const g = groups.get(r.app.environment_id) ?? {
      env: r.env,
      cluster: r.cluster,
      envId: r.app.environment_id,
      projects: new Map(),
    };
    const p = isStackService(r.app)
      ? `stack:${r.app.spec?.stack_id ?? r.app.spec?.stack ?? "?"}`
      : "standalone";
    g.projects.set(p, [...(g.projects.get(p) ?? []), r]);
    groups.set(r.app.environment_id, g);
  }
  const envGroups = [...groups.values()].sort((a, b) =>
    (a.env?.name ?? a.envId).localeCompare(b.env?.name ?? b.envId),
  );

  const run = (a: Service, action: ServiceAction) => {
    setBusy(`${a.id}:${action}`);
    act.mutate(
      { id: a.id, server: node.id, action },
      {
        onSuccess: (r) =>
          r.status === "failed"
            ? toast(r.error ?? `${action} failed`, "error")
            : toast(
                `${action} ${r.status === "running" ? "started" : "done"}: ${a.name}`,
              ),
        onError: (e) => toast(errorText(e), "error"),
        onSettled: () => setBusy(undefined),
      },
    );
  };

  const offline = node.status !== "online";
  const actionsFor = ({ app: a, inst: i }: Row): RowAction[] => {
    const jobBusy = i.status.endsWith("ing");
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
        hint:
          i.status === "pending" ? "Not deployed to this node yet" : undefined,
        onSelect: () =>
          terminals.openLogs({
            source: "service",
            appId: a.id,
            serverId: node.id,
            name: a.name,
            node: node.display_name ?? node.hostname,
          }),
      },
      {
        label: "Start",
        icon: Play,
        tone: "ok",
        disabled: !!why || live === "running",
        hint:
          why ??
          (live === "running" ? "Already running on this node" : undefined),
        onSelect: () => run(a, "start"),
      },
      {
        label: "Restart",
        icon: RotateCw,
        tone: "warn",
        disabled: !!why,
        hint: why,
        onSelect: () => setConfirm({ app: a, action: "restart" }),
      },
      {
        label: "Stop",
        icon: Square,
        tone: "bad",
        disabled: !!why || live === "stopped",
        hint:
          why ??
          (live === "stopped" ? "Already stopped on this node" : undefined),
        onSelect: () => setConfirm({ app: a, action: "stop" }),
      },
    ];
  };
  const mesh = (Array.isArray(localNames?.names) ? localNames.names : []).find(
    (n) => n?.kind === "node" && n.server_id === node.id,
  )?.mesh_address;
  // One batched runtime call for the node's running containers, only while the panel is on screen.
  const [panelRef, , panelVisible] = useSeen<HTMLDivElement>();
  const running = (Array.isArray(containers) ? containers : [])
    .filter((c) => c.state === "running")
    .map((c) => c.name);
  const runtime = useNodeRuntime(node.id, running, panelVisible);
  const ctx: Ctx = {
    node,
    host: nodeBrowseHost(node),
    mesh,
    sites,
    containers,
    names,
    canDeploy,
    busy,
    actionsFor,
    runtime,
  };

  const counts = all.reduce<Record<string, number>>((m, r) => {
    const k = runStatus(r.inst, node).label;
    m[k] = (m[k] ?? 0) + 1;
    return m;
  }, {});
  const flip = (id: string) =>
    setClosed((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });

  return (
    <div ref={panelRef}>
      <Panel
        title="Services"
        description={
          all.length
            ? `${all.length} placed · ${counts.running ?? 0} running${counts.failed ? ` · ${counts.failed} failed` : ""}${counts.stopped ? ` · ${counts.stopped} stopped` : ""}${offline ? ` · node ${node.status}` : ""}. State is what the node last reported, not a health check.`
            : "Services placed on this node."
        }
      >
        {apps.isLoading ? (
          <div className="p-4">
            <Skeleton />
          </div>
        ) : apps.isError ? (
          <div className="p-4">
            <ErrorNote error={apps.error} />
          </div>
        ) : all.length === 0 ? (
          <Empty
            icon={<Layers className="size-5" />}
            title="Nothing placed on this node"
          >
            Place a service on this node from its page under{" "}
            <Link to="/services" className="text-accent hover:underline">
              Services
            </Link>
            .
          </Empty>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
              <Segmented
                label="Kind"
                value={kind}
                onChange={setKind}
                options={[
                  { id: "all", label: "All", count: all.length },
                  {
                    id: "container",
                    label: "Container",
                    count: all.filter((r) => r.kind === "container").length,
                  },
                  {
                    id: "system",
                    label: "System",
                    count: all.filter((r) => r.kind === "system").length,
                  },
                ]}
              />
              <SearchInput
                value={q}
                onChange={setQ}
                placeholder="Search services…"
              />
              <div className="ml-auto">
                <ViewToggle
                  view={view === "cards" ? "cards" : "list"}
                  onChange={setView}
                />
              </div>
            </div>
            {rows.length === 0 ? (
              <Empty
                icon={<Layers className="size-5" />}
                title="No service matches"
              >
                Clear the search or pick another kind.
              </Empty>
            ) : (
              <div className="divide-y divide-line">
                {envGroups.map((g) => {
                  const eKey = `env:${g.envId}`;
                  const eOpen = !closed.has(eKey);
                  const n = [...g.projects.values()].reduce(
                    (s, l) => s + l.length,
                    0,
                  );
                  return (
                    <section key={g.envId}>
                      <GroupHeader
                        open={eOpen}
                        onToggle={() => flip(eKey)}
                        count={n}
                        level={0}
                      >
                        <span
                          className="truncate"
                          title={g.env?.name ?? g.envId}
                        >
                          {g.env?.name ?? "—"}
                        </span>
                        {g.cluster && (
                          <span className="truncate text-xs font-normal text-muted">
                            <span className="text-faint"> · cluster </span>
                            {g.cluster.name}
                          </span>
                        )}
                      </GroupHeader>
                      {eOpen &&
                        [...g.projects.entries()]
                          .sort(([a], [b]) =>
                            a === "standalone"
                              ? 1
                              : b === "standalone"
                                ? -1
                                : a.localeCompare(b),
                          )
                          .map(([pKey, list]) => {
                            const key = `${eKey}/${pKey}`;
                            const open = !closed.has(key);
                            const first = list[0]?.app;
                            const stackId =
                              pKey === "standalone"
                                ? undefined
                                : first?.spec?.stack_id;
                            return (
                              <div key={pKey}>
                                <GroupHeader
                                  open={open}
                                  onToggle={() => flip(key)}
                                  count={list.length}
                                  level={1}
                                >
                                  {pKey === "standalone" ? (
                                    <span className="text-muted">
                                      Standalone
                                    </span>
                                  ) : (
                                    <span className="inline-flex min-w-0 items-center gap-1">
                                      <Container
                                        className="size-3.5 shrink-0 text-faint"
                                        aria-hidden
                                      />
                                      <span className="text-faint">stack</span>
                                      {stackId ? (
                                        <Link
                                          to="/stacks/$stackId"
                                          params={{ stackId }}
                                          className="truncate hover:text-accent"
                                          onClick={(e) => e.stopPropagation()}
                                        >
                                          {first?.spec?.stack ?? stackId}
                                        </Link>
                                      ) : (
                                        <span className="truncate">
                                          {first?.spec?.stack ?? "—"}
                                        </span>
                                      )}
                                    </span>
                                  )}
                                </GroupHeader>
                                {open &&
                                  (view === "cards" ? (
                                    <div className="grid gap-2 p-3 sm:grid-cols-2 xl:grid-cols-3">
                                      {list.map((r) => (
                                        <ServiceCard
                                          key={r.app.id}
                                          r={r}
                                          ctx={ctx}
                                        />
                                      ))}
                                    </div>
                                  ) : (
                                    <Table
                                      head={[
                                        "Service",
                                        "Status",
                                        "Containers · ports · CPU/mem",
                                        "Health",
                                        "",
                                      ]}
                                    >
                                      {list.map((r) => (
                                        <ServiceRow
                                          key={r.app.id}
                                          r={r}
                                          ctx={ctx}
                                          rowProps={rm.rowProps(
                                            actionsFor(r),
                                            `Actions for ${r.app.name}`,
                                          )}
                                        />
                                      ))}
                                    </Table>
                                  ))}
                              </div>
                            );
                          })}
                    </section>
                  );
                })}
              </div>
            )}
          </>
        )}
        {rm.menu}
        <Confirm
          open={!!confirm}
          onOpenChange={(o) => !o && setConfirm(undefined)}
          title={
            confirm
              ? `${confirm.action === "stop" ? "Stop" : "Restart"} ${confirm.app.name} on ${node.display_name ?? node.hostname}?`
              : ""
          }
          body={
            confirm
              ? confirm.action === "stop"
                ? `The service stops on this node until you start it again. Ingress endpoints that route to it here lose this upstream; other nodes keep serving.`
                : `The service restarts on this node; expect a short interruption for requests routed here.`
              : ""
          }
          confirmLabel={confirm?.action === "stop" ? "Stop" : "Restart"}
          onConfirm={() => {
            if (confirm) run(confirm.app, confirm.action);
            setConfirm(undefined);
          }}
        />
      </Panel>
    </div>
  );
}
