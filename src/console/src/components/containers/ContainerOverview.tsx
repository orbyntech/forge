import { Link } from "@tanstack/react-router";
import { Cpu, ExternalLink, Folder, Globe, HardDrive, Info, Lock, MemoryStick, Network, Waypoints } from "lucide-react";
import type { ReactNode } from "react";

import { useContainerMetrics, type ContainerPoint } from "../../api/containerTelemetry";
import { useContainerStats } from "../../api/hooks";
import { nodeName, type ContainerInspect, type ContainerMount, type Server } from "../../api/types";
import { bytes, bytesRate } from "../../lib/format";
import { hourLabel, MiniArea } from "../charts/Mini";
import { ago, CopyIcon, time } from "../ui";
import { Card, FEmpty, Kpi, Pill, StatusBadge } from "../ui/forge";
import { ContainerCharts } from "./ContainerCharts";
import { OwnerLink } from "./OwnerLink";
import type { ContainerOwner } from "./owner";
import { shortId } from "../../lib/shortId";

/** A sample older than this is history, not the current value. */
const FRESH_MS = 5 * 60_000;

const icon = (i: ReactNode) => <span className="hd-ic">{i}</span>;
const count = (title: string, n: number) => (
  <h2>
    {title} <Pill>{n}</Pill>
  </h2>
);

export interface ContainerPlace {
  owner: ContainerOwner;
  /** Every list has loaded, so a missing owner means there is none. */
  ownerReady: boolean;
  project?: { id: string; name: string };
  environment?: { id: string; name: string };
}

/** Overview tab: live use, history and mounts on the left; facts, ports and networks on the right. */
export function ContainerOverview({ c, node, nodeId, place }: { c: ContainerInspect; node: Server | undefined; nodeId: string; place: ContainerPlace }) {
  return (
    <div className="split ct">
      <div className="col" style={{ gap: 14 }}>
        <LiveUse c={c} nodeId={nodeId} />
        <ContainerCharts server={nodeId} name={c.name} />
        <Mounts mounts={c.mounts} />
      </div>
      <div className="col" style={{ gap: 14 }}>
        <Details c={c} node={node} nodeId={nodeId} place={place} />
        <Ports c={c} host={node?.hostname} />
        <Networks c={c} />
      </div>
    </div>
  );
}

const HOUR = 3_600_000;
const MINUTE = 60_000;

/**
 * Averages of one figure: per hour, because a mini chart has no room for a
 * point per minute, or per minute while there are not three hours to draw.
 */
function averages(points: ContainerPoint[], pick: (p: ContainerPoint) => number) {
  const young = (points[points.length - 1]?.t ?? 0) - (points[0]?.t ?? 0) < 3 * HOUR;
  const step = young ? MINUTE : HOUR;
  const label = (t: number) => (young ? new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false }) : hourLabel(t));
  const hours = new Map<number, { sum: number; n: number }>();
  for (const p of points) {
    const t = Math.floor(p.t / step) * step;
    const h = hours.get(t) ?? { sum: 0, n: 0 };
    hours.set(t, { sum: h.sum + pick(p), n: h.n + 1 });
  }
  return [...hours].map(([t, h]) => ({ v: Math.round((h.sum / h.n) * 10) / 10, label: label(t) }));
}

function LiveUse({ c, nodeId }: { c: ContainerInspect; nodeId: string }) {
  const stats = useContainerStats(nodeId, c.id, c.running).data;
  const day = useContainerMetrics(nodeId, c.name, 24).data?.containers.find((s) => s.points.length)?.points ?? [];
  const last = day[day.length - 1];
  const net = c.running && last && Date.now() - last.t < FRESH_MS ? last : undefined;
  const idle = c.running ? undefined : "not running";
  const art = (pick: (p: ContainerPoint) => number, caption: string, color: "acc" | "acc2" | "ok", unit: string) =>
    day.length > 1 ? <MiniArea points={averages(day, pick)} color={color} unit={unit} caption={`${caption} · 24h`} /> : undefined;

  return (
    <div className="grid g3">
      <Kpi
        icon={<Cpu className="i" />}
        label="CPU"
        value={c.running && stats?.cpu_percent !== undefined ? `${stats.cpu_percent.toFixed(1)}%` : "—"}
        sub={idle ?? "100% = one core"}
        art={art((p) => p.cpu_avg, "CPU", "acc", "%")}
      />
      <Kpi
        icon={<MemoryStick className="i" />}
        label="Memory"
        value={c.running && stats?.memory_bytes !== undefined ? bytes(stats.memory_bytes) : "—"}
        sub={idle ?? (stats?.memory_limit ? `of ${bytes(stats.memory_limit)}` : "no limit reported")}
        art={art((p) => p.mem_used / 1_048_576, "Memory", "acc2", " MiB")}
      />
      <Kpi
        icon={<Waypoints className="i" />}
        label="Network in"
        value={net ? bytesRate(net.rx) : "—"}
        sub={idle ?? (net ? `out ${bytesRate(net.tx)}` : "no recent sample")}
        art={art((p) => p.rx / 1024, "Network in", "ok", " KiB/s")}
      />
    </div>
  );
}

function Mounts({ mounts }: { mounts: ContainerMount[] }) {
  return (
    <Card icon={icon(<HardDrive className="i" />)} title={count("Mounts", mounts.length)} flush>
      {mounts.length === 0 ? (
        <FEmpty icon={<HardDrive className="i" />} title="No mounts">
          Data written inside the container is lost when it is removed.
        </FEmpty>
      ) : (
        mounts.map((m) => {
          const source = m.name ?? m.source;
          return (
            <div key={m.destination ?? m.source} className="ct-mount">
              {m.type ? (
                <Pill tone={m.type === "volume" ? "acc" : "line"}>
                  {m.type === "volume" ? <HardDrive className="i" /> : <Folder className="i" />}
                  {m.type}
                </Pill>
              ) : (
                <Pill tone="line">mount</Pill>
              )}
              <span className="ct-src">
                <span className="mono sm trunc" title={m.source}>
                  {source ?? "—"}
                </span>
                {source && <CopyIcon text={source} label="Copy source" />}
              </span>
              <span className="ct-dst">
                <span className="faint" aria-label="mounted at">→</span>
                <span className="mono sm trunc" title={m.destination}>
                  {m.destination ?? "—"}
                </span>
              </span>
              {m.rw === undefined ? (
                <span />
              ) : (
                <Pill tone="line">
                  {!m.rw && <Lock className="i" />}
                  {m.rw ? "read-write" : "read-only"}
                </Pill>
              )}
            </div>
          );
        })
      )}
    </Card>
  );
}

function Details({ c, node, nodeId, place }: { c: ContainerInspect; node: Server | undefined; nodeId: string; place: ContainerPlace }) {
  const { owner, ownerReady, project, environment } = place;
  const when = (ms: number | undefined) => (ms ? <span title={time(ms)}>{ago(ms)}</span> : "—");
  const image = c.image_id?.replace(/^sha256:/, "").slice(0, 12);

  return (
    <Card title="Details" icon={icon(<Info className="i" />)}>
      <dl className="dl">
        <dt>{owner?.kind === "stack" ? "Stack" : "Service"}</dt>
        <dd>{owner ? <OwnerLink owner={owner} /> : <span className="muted">{ownerReady ? "Not managed by Forge" : "…"}</span>}</dd>
        {environment && (
          <>
            <dt>Environment</dt>
            <dd>
              {project && (
                <>
                  <Link to="/projects/$projectId" params={{ projectId: project.id }}>{project.name}</Link> <span className="faint">/</span>{" "}
                </>
              )}
              <Link to="/projects/$projectId/env/$envId" params={{ projectId: project?.id ?? "unassigned", envId: environment.id }}>{environment.name}</Link>
            </dd>
          </>
        )}
        <dt>Node</dt>
        <dd>
          <Link to="/nodes/$nodeId" params={{ nodeId }}>{node ? nodeName(node) : shortId(nodeId)}</Link>
        </dd>
        <dt>Health</dt>
        <dd>{c.health && c.running ? <StatusBadge status={c.health} /> : <span className="muted">{c.running ? "No health check" : "—"}</span>}</dd>
        <dt>Restart policy</dt>
        <dd className="mono sm">{c.restart_policy}</dd>
        <dt>{c.running ? "Started" : "Stopped"}</dt>
        <dd>{when(c.running ? c.started_at : c.finished_at)}</dd>
        <dt>Created</dt>
        <dd>{when(c.created_at)}</dd>
        {image && (
          <>
            <dt>Image ID</dt>
            <dd className="mono sm" title={c.image_id}>{image}</dd>
          </>
        )}
        {c.pid && (
          <>
            <dt>PID</dt>
            <dd className="mono sm">{c.pid}</dd>
          </>
        )}
      </dl>
    </Card>
  );
}

interface PortGroup {
  key: string;
  hostPort: string;
  port: string;
  proto: string;
  binds: string[];
}

/** One entry per mapping, so its IPv4 and IPv6 bindings show together. */
function groupPorts(ports: ContainerInspect["ports"]): PortGroup[] {
  const out = new Map<string, PortGroup>();
  for (const p of ports) {
    const [port = "", proto = "tcp"] = p.container.split("/");
    const i = p.host.lastIndexOf(":");
    const hostPort = p.host.slice(i + 1);
    const bind = i >= 0 ? p.host.slice(0, i) : "";
    const key = `${hostPort}|${port}|${proto}`;
    const g = out.get(key) ?? { key, hostPort, port, proto, binds: [] };
    if (bind && !g.binds.includes(bind)) g.binds.push(bind);
    out.set(key, g);
  }
  return [...out.values()];
}

const isLoopback = (b: string) => /^(127\.|::1|\[::1\])/.test(b);
const isAny = (b: string) => b === "0.0.0.0" || b === "::" || b === "[::]";

function reach(g: PortGroup): string {
  if (!g.hostPort) return "not published";
  if (g.binds.length > 0 && g.binds.every(isLoopback)) return "this node only";
  return g.binds.every(isAny) ? "all interfaces" : g.binds.join(", ");
}

function Ports({ c, host }: { c: ContainerInspect; host: string | undefined }) {
  const ports = groupPorts(c.ports);
  return (
    <Card title={count("Ports", ports.length)} icon={icon(<Globe className="i" />)}>
      {ports.length === 0 ? (
        <span className="muted sm">No ports exposed.</span>
      ) : (
        ports.map((g) => {
          const url = g.hostPort && g.proto === "tcp" && host && !g.binds.every(isLoopback) ? `http://${host}:${g.hostPort}` : undefined;
          return (
            <div key={g.key} className="ct-line">
              <div className="grow">
                <div className="mono sm">{g.hostPort ? `${g.hostPort} → ${g.port}` : g.port}</div>
                <div className="xs faint">
                  {g.proto} · {reach(g)}
                </div>
              </div>
              {g.hostPort && <CopyIcon text={g.hostPort} label="Copy host port" />}
              {url && (
                <a href={url} target="_blank" rel="noreferrer noopener" className="vbtn" aria-label={`Open ${url}`} title={`Open ${url} (only if your browser can reach the node)`}>
                  <ExternalLink className="i" />
                </a>
              )}
            </div>
          );
        })
      )}
    </Card>
  );
}

function Networks({ c }: { c: ContainerInspect }) {
  const ips = new Map((c.network_ips ?? []).map((n) => [n.name, n.ip]));
  return (
    <Card title={count("Networks", c.networks.length)} icon={icon(<Network className="i" />)}>
      {c.networks.length === 0 ? (
        <span className="muted sm">Not attached to any network.</span>
      ) : (
        c.networks.map((name) => {
          const ip = ips.get(name);
          return (
            <div key={name} className="ct-line">
              <div className="grow mono sm trunc" title={name}>
                {name}
              </div>
              {ip && (
                <>
                  <span className="mono sm muted">{ip}</span>
                  <CopyIcon text={ip} label={`Copy address on ${name}`} />
                </>
              )}
            </div>
          );
        })
      )}
    </Card>
  );
}
