import { Link } from "@tanstack/react-router";
import { Container, Cpu, MemoryStick } from "lucide-react";

import type { ContainerSummary } from "../../../api/hooks";
import { useStack } from "../../../api/stacks";
import type { Server } from "../../../api/types";
import { isStackService } from "../../stacks/StackBadge";
import { Badge, CopyIcon, bytes } from "../../ui";
import { Ports } from "./PortMapping";
import type { Ctx, Row } from "./types";
import { fromPublished, parsePorts, type Port } from "./utils/ports";

/** Container names of a service on this node: Forge's naming for apps, the stack's last `compose ps` for compose services. */
/** The server's `ns_slug`: an environment name as used in Compose project names. */
export function nsSlug(name: string): string {
  const s = name
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "-")
    .split("-")
    .filter(Boolean)
    .join("-");
  return /^[0-9]/.test(s) ? `ns-${s}` : s;
}

export function useContainerNames(
  r: Row,
  node: Server,
  list: ContainerSummary[] | undefined,
): string[] {
  const stack = useStack(
    isStackService(r.app) ? r.app.spec?.stack_id : undefined,
  ).data;
  if (r.kind !== "container" || r.inst.status === "pending") return [];
  if (isStackService(r.app)) {
    const n = (stack?.nodes ?? []).find((x) => x.server_id === node.id);
    const fromStack = (Array.isArray(n?.state) ? n.state : [])
      .filter((x) => x.service === r.app.spec?.service && x.name)
      .map((x) => x.name);
    if (fromStack.length) return fromStack;
    // The project is `forge-<environment>-<stack>`, matched exactly: `web` must not match `webshop`.
    const envName = r.env?.name;
    const project =
      envName && r.app.spec?.stack
        ? `forge-${nsSlug(envName)}-${r.app.spec.stack}`
        : undefined;
    if (!project) return [];
    return (list ?? [])
      .filter(
        (c) =>
          c.labels?.["com.docker.compose.service"] === r.app.spec?.service &&
          c.labels?.["com.docker.compose.project"] === project,
      )
      .map((c) => c.name);
  }
  return [
    `forge-app-${r.app.spec?.environment ?? r.env?.name ?? ""}-${r.app.name}`,
  ];
}

/** Ports for a service without a known container (system services): the published ports from local names. */
export function servicePorts(r: Row, ctx: Ctx): Port[] {
  return fromPublished(ctx.names.get(`${r.env?.name ?? ""}/${r.app.name}`));
}

/** Containers of the service on this node, each with IPs, ports and CPU/memory; or the service's published ports. */
export function Runtime({
  r,
  ctx,
  limit,
}: {
  r: Row;
  ctx: Ctx;
  limit?: number;
}) {
  const names = useContainerNames(r, ctx.node, ctx.containers);
  if (r.kind === "system") {
    const ports = servicePorts(r, ctx);
    return ports.length ? (
      <Ports ports={ports} ctx={ctx} serviceId={r.app.id} limit={limit} />
    ) : (
      <span
        className="text-xs text-faint"
        title="System services report no container, ports or metrics"
      >
        —
      </span>
    );
  }
  if (!names.length)
    return (
      <span
        className="text-xs text-faint"
        title={
          r.inst.status === "pending"
            ? "Not deployed to this node yet"
            : "No container reported yet"
        }
      >
        —
      </span>
    );
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {names.map((n) => (
        <ContainerLine
          key={n}
          name={n}
          ctx={ctx}
          serviceId={r.app.id}
          limit={limit}
          fallback={isStackService(r.app) ? [] : servicePorts(r, ctx)}
        />
      ))}
    </div>
  );
}

export function ContainerLine({
  name,
  ctx,
  fallback,
  serviceId,
  limit,
}: {
  name: string;
  ctx: Ctx;
  fallback: Port[];
  serviceId: string;
  limit?: number;
}) {
  const summary = ctx.containers?.find((c) => c.name === name);
  // Addresses and CPU/memory come from the node's one batched `runtime` call.
  const rt = ctx.runtime.get(name);
  const stats =
    rt?.running &&
    (rt.cpu_percent !== undefined || rt.memory_bytes !== undefined)
      ? rt
      : undefined;
  const ports = summary ? parsePorts(summary.ports) : fallback;
  const ips = rt?.network_ips ?? [];
  return (
    <div className="min-w-0">
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
        <Link
          to="/nodes/$nodeId/containers/$containerId"
          params={{ nodeId: ctx.node.id, containerId: name }}
          className="inline-flex min-w-0 items-center gap-1 font-mono text-[11px] text-muted hover:text-accent"
          title={`Open ${name}`}
        >
          <Container className="size-3 shrink-0" aria-hidden />
          <span className="max-w-[220px] truncate">{name}</span>
        </Link>
        {summary && summary.state !== "running" && (
          <Badge tone="warn">{summary.state || "unknown"}</Badge>
        )}
        {ips.map((ip) => (
          <span
            key={`${ip.name}:${ip.ip}`}
            className="inline-flex items-center gap-0.5 font-mono text-[11px] text-faint tabular-nums"
            title={`IP on network ${ip.name}`}
          >
            {ip.ip}
            <CopyIcon text={ip.ip} label={`Copy ${ip.ip}`} />
          </span>
        ))}
        {stats && (
          <span className="inline-flex items-center gap-2 font-mono text-[11px] text-muted tabular-nums">
            <span className="inline-flex items-center gap-0.5" title="CPU">
              <Cpu className="size-3" aria-hidden />
              {stats.cpu_percent !== undefined
                ? `${stats.cpu_percent.toFixed(1)}%`
                : "—"}
            </span>
            <span
              className="inline-flex items-center gap-0.5"
              title={
                stats.memory_limit
                  ? `Memory of ${bytes(stats.memory_limit)} limit`
                  : "Memory"
              }
            >
              <MemoryStick className="size-3" aria-hidden />
              {stats.memory_bytes !== undefined
                ? bytes(stats.memory_bytes)
                : "—"}
            </span>
          </span>
        )}
      </div>
      {ports.length > 0 && (
        <Ports ports={ports} ctx={ctx} serviceId={serviceId} limit={limit} />
      )}
    </div>
  );
}
