import { Link } from "@tanstack/react-router";

import { useServers, useServicePorts } from "../../api/hooks";
import { nodeName, type ServicePort } from "../../api/types";
import { Badge, CopyValue, Skeleton } from "../ui";
import { Card } from "../ui/forge";
import { portCommand } from "./parts";
import { shortId } from "../../lib/shortId";

/**
 * Read-only "Ports" card of a service page: port · role · nodes · the
 * `forge tunnel open …` line that reaches it from a computer. Renders
 * nothing when the service has no known ports.
 */
export function ServicePorts({ kind, service, only, className = "" }: { kind: "app" | "stack" | "package"; /** The service's id, the stack's id or the package's name. A name alone would also match a service of another environment. */ service: string | undefined; /** Stack pages for one service: show only this service. */ only?: string; className?: string }) {
  const q = useServicePorts(service, kind);
  const nodes = useServers().data ?? [];
  const data = q.data;
  if (!service) return null;
  if (q.isLoading) return <Skeleton rows={1} />;
  if (!data || !data.supported) return null;

  // One line per (service, port, role); nodes collected.
  const rows = new Map<string, { e: ServicePort; nodes: ServicePort[] }>();
  for (const e of data.entries) {
    if (only && e.service !== only) continue;
    const key = `${e.id}:${e.port}:${e.role ?? ""}`;
    const r = kind === "package" ? undefined : rows.get(key);
    if (!r) rows.set(kind === "package" ? `${key}:${e.server_id}` : key, { e, nodes: [e] });
    else if (!r.nodes.some((n) => n.server_id === e.server_id)) r.nodes.push(e);
  }
  const perService = new Map<string, number>();
  for (const { e } of rows.values()) perService.set(e.id, (perService.get(e.id) ?? 0) + 1);
  if (rows.size === 0 && !data.error) return null;

  const label = (e: ServicePort) => {
    const n = nodes.find((s) => s.id === e.server_id);
    return n ? nodeName(n) : e.server || shortId(e.server_id);
  };

  return (
    <Card flush className={className} title="Ports" sub="Open one on your own computer with the forge CLI; the tunnel stays private to you.">
      {data.error ? (
        <p className="px-4 py-3 text-xs text-bad">{data.error}</p>
      ) : (
        <ul className="divide-y divide-line">
          {[...rows.entries()].map(([key, { e, nodes: on }]) => (
            <li key={key} className="space-y-2 px-4 py-3">
              <div className="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1 text-xs">
                <span className="font-mono text-sm-dense font-semibold tabular-nums">{e.port}</span>
                {e.role && <Badge tone="muted">{e.role}</Badge>}
                {e.service && <span className="truncate font-mono">{e.service}</span>}
                <span className="text-faint">on</span>
                {on.map((n) => (
                  <Link key={n.server_id} to="/nodes/$nodeId" params={{ nodeId: n.server_id }} className="max-w-48 truncate text-accent hover:underline" title={n.dial_ip ? `${label(n)} · listens on ${n.dial_ip}` : label(n)}>
                    {label(n)}
                  </Link>
                ))}
              </div>
              <div className="flex min-w-0 rounded-md border border-line bg-panel-2 px-3 py-1.5">
                <CopyValue text={portCommand(on[0] ?? e, (perService.get(e.id) ?? 0) > 1)} label="command" />
              </div>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}
