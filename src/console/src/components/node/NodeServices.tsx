import { Link } from "@tanstack/react-router";
import { ChevronRight, Container, Cpu, Layers, Loader2, MemoryStick, Play, RotateCw, ScrollText, Square } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { ApiError } from "../../api/client";
import {
  nodeBrowseHost,
  useAllEnvironments,
  useClusters,
  useContainerInspect,
  useContainerStats,
  useLocalNames,
  useMe,
  useNodeContainers,
  useServiceAction,
  useServiceHealth,
  useServices,
  type ContainerSummary,
  type ServiceAction,
} from "../../api/hooks";
import { domainHref, siteTargets, useSites, type Site } from "../../api/ingress";
import { useStack } from "../../api/stacks";
import type { Cluster, Environment, PublishedPort, Role, Server, Service, ServiceInstance } from "../../api/types";
import { useTerminals } from "../../app/terminals";
import { errorText, useToast } from "../../app/toast";
import { InstanceHealthBadge } from "../health/InstanceHealth";
import { liveState, type LiveState } from "../InstanceState";
import { isStackService } from "../stacks/StackBadge";
import {
  Badge,
  Confirm,
  CopyIcon,
  Empty,
  ErrorNote,
  Panel,
  RowMenu,
  type RowAction,
  SearchInput,
  Segmented,
  Skeleton,
  Table,
  Tag,
  Tip,
  Td,
  ViewToggle,
  ago,
  bytes,
  time,
  useRowMenu,
  useViewPref,
} from "../ui";

/** Roles that grant `deploy` (start/stop/restart). The server enforces it; this only disables the menu items. */
const DEPLOYERS: Role[] = ["platform_admin", "workspace_admin", "operator", "developer"];

type Kind = "container" | "system";
type KindFilter = "all" | Kind;
const kindOf = (a: Service): Kind => (a.runtime === "container" || a.runtime === "compose-service" ? "container" : "system");

const deployTone = (s: string): "ok" | "bad" | "warn" | "accent" | "muted" =>
  s === "deployed" ? "ok" : s === "failed" || s === "stranded" ? "bad" : s === "drifted" ? "warn" : s.endsWith("ing") ? "accent" : "muted";

/** Role + live state as one status: active shows what actually runs; standby and disabled say so. */
function runStatus(i: ServiceInstance, node: Server): LiveState {
  const role = String(i.role ?? "");
  if (role === "disabled") return { kind: "stopped", label: "disabled", tone: "muted", why: "Placement disabled: Forge doesn't run it here" };
  const live = liveState(i, node);
  if (role === "standby" && live.kind !== "running") return { kind: live.kind, label: "standby", tone: "muted", why: `Standby placement; takes over when the active one fails (${live.why})` };
  if (i.desired === "stopped" && live.kind === "stopped") return { ...live, why: "Stopped on purpose; Forge keeps it stopped until you start it" };
  return live;
}

/** One published (or internal) port of a container. */
interface Port {
  host?: number;
  target: number;
  proto: string;
  /** Ports in a collapsed range (`host…host+span-1 → target…target+span-1`); 1 for a single port. */
  span: number;
  /** The address the port is bound to when not every address (`127.0.0.1`, `::1`, a specific IP). */
  ip?: string;
}

/** Wildcard bindings (every address) are the node's address; anything else is shown as bound. */
const WILDCARDS = new Set(["", "0.0.0.0", "::", "[::]"]);
const isLoopback = (ip: string | undefined) => !!ip && (ip.startsWith("127.") || ip === "::1" || ip === "[::1]");

/** Collapses consecutive mappings (same proto, both offsets +1) into range entries. */
function collapse(ports: Port[]): Port[] {
  const out: Port[] = [];
  for (const p of ports) {
    const last = out[out.length - 1];
    if (last && last.proto === p.proto && last.ip === p.ip && !!last.host === !!p.host && p.target === last.target + last.span && (!p.host || p.host === (last.host ?? 0) + last.span)) last.span += 1;
    else out.push({ ...p });
  }
  return out;
}

const range = (from: number, span: number) => (span > 1 ? `${from}-${from + span - 1}` : `${from}`);

/** Parses the agent's `ip:public->private/proto` or `private/proto` list entries; duplicates (IPv4/IPv6) collapse. */
function parsePorts(list: string[] | undefined): Port[] {
  const out = new Map<string, Port>();
  for (const s of Array.isArray(list) ? list : []) {
    const m = /^(.*):(\d+)->(\d+)\/(\w+)$/.exec(s) ?? /^()()(\d+)\/(\w+)$/.exec(s);
    if (!m) continue;
    const ip = WILDCARDS.has(m[1] ?? "") ? undefined : m[1];
    const p: Port = { host: m[2] ? Number(m[2]) : undefined, target: Number(m[3]), proto: m[4] ?? "tcp", span: 1, ...(ip ? { ip } : {}) };
    out.set(`${p.ip ?? ""}|${p.host ?? ""}:${p.target}/${p.proto}`, p);
  }
  return collapse([...out.values()].sort((a, b) => a.proto.localeCompare(b.proto) || (a.ip ?? "").localeCompare(b.ip ?? "") || (a.host ?? 1e9) - (b.host ?? 1e9) || a.target - b.target));
}

const fromPublished = (ps: PublishedPort[] | undefined): Port[] =>
  collapse(
    (Array.isArray(ps) ? ps : [])
      .filter((p) => p && typeof p.target === "number")
      .map((p) => ({ host: p.port || undefined, target: p.target, proto: p.proto || "tcp", span: 1 }))
      .sort((a, b) => a.proto.localeCompare(b.proto) || (a.host ?? 1e9) - (b.host ?? 1e9) || a.target - b.target),
  );

/** Fetch only once the element scrolls into view (`seen`); `visible` says whether it is in view now, for polling. */
function useSeen<T extends Element>() {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      setSeen(true);
      setVisible(true);
      return;
    }
    const io = new IntersectionObserver((es) => {
      const on = es.some((e) => e.isIntersecting);
      setVisible(on);
      if (on) setSeen(true);
    });
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return [ref, seen, visible] as const;
}

interface Row {
  app: Service;
  inst: ServiceInstance;
  env?: Environment;
  cluster?: Cluster;
  kind: Kind;
}

type Pending = { app: Service; action: "stop" | "restart" };

/** Shared context of the rows and cards. */
interface Ctx {
  node: Server;
  host?: string;
  containers?: ContainerSummary[];
  names: Map<string, PublishedPort[]>;
  /** The node's mesh IP, from local names. */
  mesh?: string;
  sites: Site[];
  canDeploy: boolean;
  busy?: string;
  actionsFor: (r: Row) => RowAction[];
}

/** Every service instance placed on this node, grouped by environment and stack, with its containers, ports and live state. */
export function NodeServices({ node }: { node: Server }) {
  const apps = useServices();
  const environments = useAllEnvironments().data ?? [];
  const clusters = useClusters().data ?? [];
  const bindings = useMe().data?.bindings;
  const canDeploy = (Array.isArray(bindings) ? bindings : []).some((b) => DEPLOYERS.includes(b.role));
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
    if (n?.kind === "service" && n.server_id === node.id && n.app) names.set(n.app, Array.isArray(n.ports) ? n.ports : []);

  const all: Row[] = [];
  for (const a of Array.isArray(apps.data) ? apps.data : []) {
    const inst = (Array.isArray(a.instances) ? a.instances : []).find((i) => i.server_id === node.id);
    if (!inst) continue;
    const env = environments.find((n) => n.id === a.environment_id);
    all.push({ app: a, inst, env, cluster: clusters.find((c) => c.id === env?.cluster_id), kind: kindOf(a) });
  }
  const needle = q.trim().toLowerCase();
  const rows = all
    .filter((r) => kind === "all" || r.kind === kind)
    .filter((r) => !needle || [r.app.name, r.app.spec?.stack, r.env?.name, r.cluster?.name, r.app.runtime].some((s) => (s ?? "").toLowerCase().includes(needle)))
    .sort((x, y) => x.app.name.localeCompare(y.app.name));

  // environment → project (stack or standalone)
  const groups = new Map<string, { env?: Environment; cluster?: Cluster; envId: string; projects: Map<string, Row[]> }>();
  for (const r of rows) {
    const g = groups.get(r.app.environment_id) ?? { env: r.env, cluster: r.cluster, envId: r.app.environment_id, projects: new Map() };
    const p = isStackService(r.app) ? `stack:${r.app.spec?.stack_id ?? r.app.spec?.stack ?? "?"}` : "standalone";
    g.projects.set(p, [...(g.projects.get(p) ?? []), r]);
    groups.set(r.app.environment_id, g);
  }
  const envGroups = [...groups.values()].sort((a, b) => (a.env?.name ?? a.envId).localeCompare(b.env?.name ?? b.envId));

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
      { label: "Logs", icon: ScrollText, tone: "accent", disabled: i.status === "pending", hint: i.status === "pending" ? "Not deployed to this node yet" : undefined, onSelect: () => terminals.openLogs({ source: "service", appId: a.id, serverId: node.id, name: a.name, node: node.display_name ?? node.hostname }) },
      { label: "Start", icon: Play, tone: "ok", disabled: !!why || live === "running", hint: why ?? (live === "running" ? "Already running on this node" : undefined), onSelect: () => run(a, "start") },
      { label: "Restart", icon: RotateCw, tone: "warn", disabled: !!why, hint: why, onSelect: () => setConfirm({ app: a, action: "restart" }) },
      { label: "Stop", icon: Square, tone: "bad", disabled: !!why || live === "stopped", hint: why ?? (live === "stopped" ? "Already stopped on this node" : undefined), onSelect: () => setConfirm({ app: a, action: "stop" }) },
    ];
  };
  const mesh = (Array.isArray(localNames?.names) ? localNames.names : []).find((n) => n?.kind === "node" && n.server_id === node.id)?.mesh_address;
  const ctx: Ctx = { node, host: nodeBrowseHost(node), mesh, sites, containers, names, canDeploy, busy, actionsFor };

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
        <Empty icon={<Layers className="size-5" />} title="Nothing placed on this node">
          Place a service on this node from its page under <Link to="/services" className="text-accent hover:underline">Services</Link>.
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
                { id: "container", label: "Container", count: all.filter((r) => r.kind === "container").length },
                { id: "system", label: "System", count: all.filter((r) => r.kind === "system").length },
              ]}
            />
            <SearchInput value={q} onChange={setQ} placeholder="Search services…" />
            <div className="ml-auto">
              <ViewToggle view={view === "cards" ? "cards" : "list"} onChange={setView} />
            </div>
          </div>
          {rows.length === 0 ? (
            <Empty icon={<Layers className="size-5" />} title="No service matches">
              Clear the search or pick another kind.
            </Empty>
          ) : (
            <div className="divide-y divide-line">
              {envGroups.map((g) => {
                const eKey = `env:${g.envId}`;
                const eOpen = !closed.has(eKey);
                const n = [...g.projects.values()].reduce((s, l) => s + l.length, 0);
                return (
                  <section key={g.envId}>
                    <GroupHeader open={eOpen} onToggle={() => flip(eKey)} count={n} level={0}>
                      <span className="truncate" title={g.env?.name ?? g.envId}>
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
                        .sort(([a], [b]) => (a === "standalone" ? 1 : b === "standalone" ? -1 : a.localeCompare(b)))
                        .map(([pKey, list]) => {
                          const key = `${eKey}/${pKey}`;
                          const open = !closed.has(key);
                          const first = list[0]?.app;
                          const stackId = pKey === "standalone" ? undefined : first?.spec?.stack_id;
                          return (
                            <div key={pKey}>
                              <GroupHeader open={open} onToggle={() => flip(key)} count={list.length} level={1}>
                                {pKey === "standalone" ? (
                                  <span className="text-muted">Standalone</span>
                                ) : (
                                  <span className="inline-flex min-w-0 items-center gap-1">
                                    <Container className="size-3.5 shrink-0 text-faint" aria-hidden />
                                    <span className="text-faint">stack</span>
                                    {stackId ? (
                                      <Link to="/stacks/$stackId" params={{ stackId }} className="truncate hover:text-accent" onClick={(e) => e.stopPropagation()}>
                                        {first?.spec?.stack ?? stackId}
                                      </Link>
                                    ) : (
                                      <span className="truncate">{first?.spec?.stack ?? "—"}</span>
                                    )}
                                  </span>
                                )}
                              </GroupHeader>
                              {open &&
                                (view === "cards" ? (
                                  <div className="grid gap-2 p-3 sm:grid-cols-2 xl:grid-cols-3">
                                    {list.map((r) => (
                                      <ServiceCard key={r.app.id} r={r} ctx={ctx} />
                                    ))}
                                  </div>
                                ) : (
                                  <Table head={["Service", "Status", "Containers · ports · CPU/mem", "Health", ""]}>
                                    {list.map((r) => (
                                      <ServiceRow key={r.app.id} r={r} ctx={ctx} rowProps={rm.rowProps(actionsFor(r), `Actions for ${r.app.name}`)} />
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
        title={confirm ? `${confirm.action === "stop" ? "Stop" : "Restart"} ${confirm.app.name} on ${node.display_name ?? node.hostname}?` : ""}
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
  );
}

function GroupHeader({ open, onToggle, count, level, children }: { open: boolean; onToggle: () => void; count: number; level: 0 | 1; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-expanded={open}
      className={`press flex w-full min-w-0 items-center gap-1.5 text-left focus-visible:outline-2 focus-visible:outline-accent ${level === 0 ? "bg-panel-2/60 px-3 py-1.5 text-[13px] font-medium" : "border-t border-line py-1 pr-3 pl-7 text-xs font-medium"}`}
    >
      <ChevronRight className={`size-3.5 shrink-0 text-muted transition-transform duration-[var(--motion-fast)] ${open ? "rotate-90" : ""}`} aria-hidden />
      <span className="flex min-w-0 items-center gap-1">{children}</span>
      <span className="shrink-0 font-mono text-[11px] font-normal text-faint tabular-nums">{count}</span>
    </button>
  );
}

/** Container names of a service on this node: Forge's naming for apps, the stack's last `compose ps` for compose services. */
/** The server's `ns_slug`: an environment name as used in Compose project names. */
function nsSlug(name: string): string {
  const s = name.toLowerCase().replace(/[^a-z0-9]/g, "-").split("-").filter(Boolean).join("-");
  return /^[0-9]/.test(s) ? `ns-${s}` : s;
}

function useContainerNames(r: Row, node: Server, list: ContainerSummary[] | undefined): string[] {
  const stack = useStack(isStackService(r.app) ? r.app.spec?.stack_id : undefined).data;
  if (r.kind !== "container" || r.inst.status === "pending") return [];
  if (isStackService(r.app)) {
    const n = (stack?.nodes ?? []).find((x) => x.server_id === node.id);
    const fromStack = (Array.isArray(n?.state) ? n.state : []).filter((x) => x.service === r.app.spec?.service && x.name).map((x) => x.name);
    if (fromStack.length) return fromStack;
    // The project is `forge-<environment>-<stack>`, matched exactly: `web` must not match `webshop`.
    const envName = r.env?.name;
    const project = envName && r.app.spec?.stack ? `forge-${nsSlug(envName)}-${r.app.spec.stack}` : undefined;
    if (!project) return [];
    return (list ?? []).filter((c) => c.labels?.["com.docker.compose.service"] === r.app.spec?.service && c.labels?.["com.docker.compose.project"] === project).map((c) => c.name);
  }
  return [`forge-app-${r.app.spec?.environment ?? r.env?.name ?? ""}-${r.app.name}`];
}

/** Ports for a service without a known container (system services): the published ports from local names. */
function servicePorts(r: Row, ctx: Ctx): Port[] {
  return fromPublished(ctx.names.get(`${r.env?.name ?? ""}/${r.app.name}`));
}

function StatusTags({ r, node, stacked }: { r: Row; node: Server; stacked?: boolean }) {
  const s = runStatus(r.inst, node);
  const i = r.inst;
  return (
    <div className={`flex min-w-0 gap-1 ${stacked ? "flex-col items-start" : "flex-wrap items-center"}`}>
      <Tag label="state" tone={s.tone} title={s.why}>
        {s.label}
      </Tag>
      <Tag label="deploy" tone={deployTone(i.status ?? "")} title={`Updated ${time(i.updated_at)}${i.deployed_release ? ` · release ${i.deployed_release}` : ""}`}>
        {i.status || "—"}
      </Tag>
      {i.last_error && (
        <span className="block max-w-[240px] truncate text-[11px] text-bad" title={i.last_error}>
          {i.last_error}
        </span>
      )}
    </div>
  );
}

function ServiceName({ r }: { r: Row }) {
  const a = r.app;
  return (
    <div className="min-w-0">
      <Link to="/services/$serviceId" params={{ serviceId: a.id }} className="block max-w-[240px] truncate text-[13px] font-medium hover:text-accent" title={a.name}>
        {a.name}
      </Link>
      <div className="flex items-center gap-1.5 text-[11px] text-faint">
        <span>{r.kind}</span>
        {isStackService(a) && a.spec?.service && <span className="truncate font-mono">· {a.spec.service}</span>}
        <span className="font-mono tabular-nums" title={time(r.inst.updated_at)}>
          · {ago(r.inst.updated_at)}
        </span>
      </div>
    </div>
  );
}

/** Containers of the service on this node, each with IPs, ports and CPU/memory; or the service's published ports. */
function Runtime({ r, ctx, limit }: { r: Row; ctx: Ctx; limit?: number }) {
  const names = useContainerNames(r, ctx.node, ctx.containers);
  if (r.kind === "system") {
    const ports = servicePorts(r, ctx);
    return ports.length ? <Ports ports={ports} ctx={ctx} serviceId={r.app.id} limit={limit} /> : <span className="text-xs text-faint" title="System services report no container, ports or metrics">—</span>;
  }
  if (!names.length) return <span className="text-xs text-faint" title={r.inst.status === "pending" ? "Not deployed to this node yet" : "No container reported yet"}>—</span>;
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {names.map((n) => (
        <ContainerLine key={n} name={n} ctx={ctx} serviceId={r.app.id} limit={limit} fallback={isStackService(r.app) ? [] : servicePorts(r, ctx)} />
      ))}
    </div>
  );
}

function ContainerLine({ name, ctx, fallback, serviceId, limit }: { name: string; ctx: Ctx; fallback: Port[]; serviceId: string; limit?: number }) {
  const [ref, seen, visible] = useSeen<HTMLDivElement>();
  const summary = ctx.containers?.find((c) => c.name === name);
  const running = !summary || summary.state === "running";
  const inspect = useContainerInspect(ctx.node.id, name, { enabled: seen && !!summary }).data?.result;
  // Stats poll, so only while the line is on screen.
  const stats = useContainerStats(ctx.node.id, name, visible && !!summary && running).data;
  const ports = summary ? parsePorts(summary.ports) : fallback;
  const ips = Array.isArray(inspect?.network_ips) ? inspect.network_ips : [];
  return (
    <div ref={ref} className="min-w-0">
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
        <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: ctx.node.id, containerId: name }} className="inline-flex min-w-0 items-center gap-1 font-mono text-[11px] text-muted hover:text-accent" title={`Open ${name}`}>
          <Container className="size-3 shrink-0" aria-hidden />
          <span className="max-w-[220px] truncate">{name}</span>
        </Link>
        {summary && summary.state !== "running" && <Badge tone="warn">{summary.state || "unknown"}</Badge>}
        {ips.map((ip) => (
          <span key={`${ip.name}:${ip.ip}`} className="inline-flex items-center gap-0.5 font-mono text-[11px] text-faint tabular-nums" title={`IP on network ${ip.name}`}>
            {ip.ip}
            <CopyIcon text={ip.ip} label={`Copy ${ip.ip}`} />
          </span>
        ))}
        {stats && (
          <span className="inline-flex items-center gap-2 font-mono text-[11px] text-muted tabular-nums">
            <span className="inline-flex items-center gap-0.5" title="CPU">
              <Cpu className="size-3" aria-hidden />
              {stats.cpu_percent !== undefined ? `${stats.cpu_percent.toFixed(1)}%` : "—"}
            </span>
            <span className="inline-flex items-center gap-0.5" title={stats.memory_limit ? `Memory of ${bytes(stats.memory_limit)} limit` : "Memory"}>
              <MemoryStick className="size-3" aria-hidden />
              {stats.memory_bytes !== undefined ? bytes(stats.memory_bytes) : "—"}
            </span>
          </span>
        )}
      </div>
      {ports.length > 0 && <Ports ports={ports} ctx={ctx} serviceId={serviceId} limit={limit} />}
    </div>
  );
}

const inRange = (x: number, from: number, span: number) => x >= from && x < from + span;

/** Endpoint domains that route to this service on `port` (container or published), with their scheme. */
function domainsFor(sites: Site[], serviceId: string, p: Port): { url?: string; name: string }[] {
  const out: { url?: string; name: string }[] = [];
  for (const s of sites) {
    if (!siteTargets(s).some((t) => t.kind === "app" && t.service_id === serviceId && (inRange(t.port, p.target, p.span) || (!!p.host && inRange(t.port, p.host, p.span))))) continue;
    const scheme = s.config?.spec?.tls && s.config.spec.tls !== "off" ? "https" : "http";
    for (const d of Array.isArray(s.config?.spec?.domains) ? s.config.spec.domains : []) if (d) out.push({ name: d, url: domainHref(d, scheme) });
  }
  return out;
}

function PortCard({ p, ctx, serviceId, mapping }: { p: Port; ctx: Ctx; serviceId: string; mapping: string }) {
  const domains = domainsFor(ctx.sites, serviceId, p);
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="font-mono text-[12px] tabular-nums break-all">{mapping}</div>
      {!p.host && <div className="text-[11px] text-muted">Internal only: exposed on the container network, not published on the node.</div>}
      {p.host && isLoopback(p.ip) && <div className="text-[11px] text-muted">Bound to {p.ip}: reachable only from the node itself.</div>}
      {p.host && p.ip && !isLoopback(p.ip) && <div className="text-[11px] text-muted">Bound to {p.ip} only, not every address of the node.</div>}
      <div>
        <div className="mb-0.5 text-[10px] tracking-wide text-faint uppercase">Domains</div>
        {domains.length ? (
          <ul className="flex flex-col gap-0.5">
            {domains.map((d) => (
              <li key={d.name} className="min-w-0 truncate">
                {d.url ? (
                  <a href={d.url} target="_blank" rel="noreferrer" className="font-mono text-[11px] text-accent hover:underline" title={d.url}>
                    {d.url}
                  </a>
                ) : (
                  <span className="font-mono text-[11px]" title={`Wildcard: matches any name under ${d.name.slice(2)}`}>
                    {d.name}
                  </span>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <div className="text-[11px] text-faint">No endpoint routes to this port</div>
        )}
      </div>
      <div className="flex min-w-0 items-baseline gap-1.5 border-t border-line pt-1.5 text-[11px]">
        <span className="text-faint">Node</span>
        <span className="min-w-0 truncate font-medium">{ctx.node.display_name ?? ctx.node.hostname}</span>
        {ctx.node.display_name && ctx.node.hostname !== ctx.node.display_name && <span className="truncate font-mono text-muted">{ctx.node.hostname}</span>}
        <span className="shrink-0 font-mono text-muted tabular-nums">{ctx.mesh ? `mesh ${ctx.mesh}` : ""}</span>
      </div>
    </div>
  );
}

/** `host:20719 → 8080/tcp`, `host:30000-30010 → 30000-30010/udp` or `8080/tcp` for an unpublished port. */
function mappingOf(p: Port, host: string | undefined): string {
  const target = `${range(p.target, p.span)}/${p.proto}`;
  const addr = p.ip ? (p.ip.includes(":") && !p.ip.startsWith("[") ? `[${p.ip}]` : p.ip) : (host ?? "node");
  return p.host ? `${addr}:${range(p.host, p.span)} → ${target}` : target;
}

const chip = "inline-flex max-w-full min-w-0 items-center gap-1 rounded border border-line px-1 font-mono text-[11px] leading-4 tabular-nums focus-visible:outline-2 focus-visible:outline-accent";

/** Port chips with a details popover; past `limit`, a "+N" chip lists the rest. Chips are not links. */
function Ports({ ports, ctx, serviceId, limit }: { ports: Port[]; ctx: Ctx; serviceId: string; limit?: number }) {
  const shown = limit !== undefined && ports.length > limit + 1 ? ports.slice(0, limit) : ports;
  const rest = ports.slice(shown.length);
  return (
    <ul className="mt-0.5 flex min-w-0 flex-wrap gap-1 pl-4">
      {shown.map((p) => (
        <li key={`${p.proto}:${p.ip ?? ""}:${p.host ?? "i"}:${p.target}`} className="min-w-0">
          <PortChip p={p} ctx={ctx} serviceId={serviceId} />
        </li>
      ))}
      {rest.length > 0 && (
        <li>
          <Tip
            content={
              <div className="flex flex-col gap-1">
                <div className="text-[10px] tracking-wide text-faint uppercase">All {ports.length} ports</div>
                <ul className="flex flex-col gap-0.5">
                  {ports.map((p) => (
                    <li key={`${p.proto}:${p.ip ?? ""}:${p.host ?? "i"}:${p.target}`} className="font-mono text-[11px] tabular-nums break-all">
                      {mappingOf(p, ctx.host)}
                      {!p.host && <span className="ml-1 font-sans text-faint">internal</span>}
                    </li>
                  ))}
                </ul>
              </div>
            }
          >
            <button type="button" className={`${chip} text-muted`} aria-label={`${rest.length} more ports`}>
              +{rest.length}
            </button>
          </Tip>
        </li>
      )}
    </ul>
  );
}

function PortChip({ p, ctx, serviceId }: { p: Port; ctx: Ctx; serviceId: string }) {
  const mapping = mappingOf(p, ctx.host);
  const card = <PortCard p={p} ctx={ctx} serviceId={serviceId} mapping={mapping} />;
  return (
    <Tip content={card}>
      <button type="button" className={`${chip} ${p.host ? "text-fg" : "text-faint"}`} aria-label={`Port ${mapping}`}>
        {p.host ? (
          <>
            <span className="truncate">{range(p.host, p.span)}</span>
            <span className="text-faint">→</span>
            <span className="truncate text-muted">
              {range(p.target, p.span)}/{p.proto}
            </span>
          </>
        ) : (
          <>
            <span className="truncate">
              {range(p.target, p.span)}/{p.proto}
            </span>
            <span className="font-sans">internal</span>
          </>
        )}
      </button>
    </Tip>
  );
}

function Busy({ r, ctx }: { r: Row; ctx: Ctx }) {
  return ctx.busy?.startsWith(`${r.app.id}:`) ? <Loader2 className="mr-1 inline size-3.5 animate-spin text-muted" aria-label="Working" /> : null;
}

function ServiceRow({ r, ctx, rowProps }: { r: Row; ctx: Ctx; rowProps: object }) {
  return (
    <tr {...rowProps}>
      <Td className="w-[220px]">
        <ServiceName r={r} />
      </Td>
      <Td className="w-[150px]">
        <StatusTags r={r} node={ctx.node} stacked />
      </Td>
      <Td className="min-w-[260px]">
        <Runtime r={r} ctx={ctx} limit={3} />
      </Td>
      <Td>{isStackService(r.app) ? <span className="text-xs text-faint" title="Compose services have no Forge health checks">—</span> : <HealthCell appId={r.app.id} node={ctx.node} />}</Td>
      <Td className="text-right whitespace-nowrap">
        <Busy r={r} ctx={ctx} />
        <RowMenu actions={ctx.actionsFor(r)} label={`Actions for ${r.app.name}`} />
      </Td>
    </tr>
  );
}

function ServiceCard({ r, ctx }: { r: Row; ctx: Ctx }) {
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded-md border border-line bg-panel p-2.5">
      <div className="flex min-w-0 items-start gap-2">
        <div className="min-w-0 flex-1">
          <ServiceName r={r} />
        </div>
        <Busy r={r} ctx={ctx} />
        <RowMenu actions={ctx.actionsFor(r)} label={`Actions for ${r.app.name}`} />
      </div>
      <StatusTags r={r} node={ctx.node} />
      <div className="min-w-0 border-t border-line pt-2">
        <Runtime r={r} ctx={ctx} />
      </div>
      {!isStackService(r.app) && (
        <div className="flex items-center gap-1.5 text-[11px] text-faint">
          health <HealthCell appId={r.app.id} node={ctx.node} />
        </div>
      )}
    </div>
  );
}

/** Health of one app on this node, fetched only once it scrolls into view (one request per app). */
function HealthCell({ appId, node }: { appId: string; node: Server }) {
  const [ref, seen] = useSeen<HTMLSpanElement>();
  const q = useServiceHealth(appId, { enabled: seen, live: true });
  const name = node.display_name ?? node.hostname;
  const list = Array.isArray(q.data?.instances) ? q.data.instances : [];
  return (
    <span ref={ref} className="inline-flex">
      {q.data ? (
        <InstanceHealthBadge health={list.find((h) => h.server_id === node.id)} nodeName={name} />
      ) : q.isError ? (
        <span className="text-xs text-faint" title={q.error instanceof ApiError && q.error.status === 404 ? "This server doesn't report health" : q.error instanceof ApiError && q.error.status === 403 ? "Needs health.view on this service" : "Couldn't load health"}>
          —
        </span>
      ) : (
        <span className="text-xs text-faint" aria-label="Loading health">…</span>
      )}
    </span>
  );
}
