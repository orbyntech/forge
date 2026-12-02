import { Tip } from "../../ui";
import type { Ctx } from "./types";
import {
  domainsFor,
  isLoopback,
  mappingOf,
  range,
  type Port,
} from "./utils/ports";

export function PortCard({
  p,
  ctx,
  serviceId,
  mapping,
}: {
  p: Port;
  ctx: Ctx;
  serviceId: string;
  mapping: string;
}) {
  const domains = domainsFor(ctx.sites, serviceId, p);
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="font-mono text-[12px] tabular-nums break-all">
        {mapping}
      </div>
      {!p.host && (
        <div className="text-[11px] text-muted">
          Internal only: exposed on the container network, not published on the
          node.
        </div>
      )}
      {p.host && isLoopback(p.ip) && (
        <div className="text-[11px] text-muted">
          Bound to {p.ip}: reachable only from the node itself.
        </div>
      )}
      {p.host && p.ip && !isLoopback(p.ip) && (
        <div className="text-[11px] text-muted">
          Bound to {p.ip} only, not every address of the node.
        </div>
      )}
      <div>
        <div className="mb-0.5 text-[10px] tracking-wide text-faint uppercase">
          Domains
        </div>
        {domains.length ? (
          <ul className="flex flex-col gap-0.5">
            {domains.map((d) => (
              <li key={d.name} className="min-w-0 truncate">
                {d.url ? (
                  <a
                    href={d.url}
                    target="_blank"
                    rel="noreferrer"
                    className="font-mono text-[11px] text-accent hover:underline"
                    title={d.url}
                  >
                    {d.url}
                  </a>
                ) : (
                  <span
                    className="font-mono text-[11px]"
                    title={`Wildcard: matches any name under ${d.name.slice(2)}`}
                  >
                    {d.name}
                  </span>
                )}
              </li>
            ))}
          </ul>
        ) : (
          <div className="text-[11px] text-faint">
            No endpoint routes to this port
          </div>
        )}
      </div>
      <div className="flex min-w-0 items-baseline gap-1.5 border-t border-line pt-1.5 text-[11px]">
        <span className="text-faint">Node</span>
        <span className="min-w-0 truncate font-medium">
          {ctx.node.display_name ?? ctx.node.hostname}
        </span>
        {ctx.node.display_name &&
          ctx.node.hostname !== ctx.node.display_name && (
            <span className="truncate font-mono text-muted">
              {ctx.node.hostname}
            </span>
          )}
        <span className="shrink-0 font-mono text-muted tabular-nums">
          {ctx.mesh ? `mesh ${ctx.mesh}` : ""}
        </span>
      </div>
    </div>
  );
}

export const chip =
  "inline-flex max-w-full min-w-0 items-center gap-1 rounded border border-line px-1 font-mono text-[11px] leading-4 tabular-nums focus-visible:outline-2 focus-visible:outline-accent";

/** Port chips with a details popover; past `limit`, a "+N" chip lists the rest. Chips are not links. */
export function Ports({
  ports,
  ctx,
  serviceId,
  limit,
}: {
  ports: Port[];
  ctx: Ctx;
  serviceId: string;
  limit?: number;
}) {
  const shown =
    limit !== undefined && ports.length > limit + 1
      ? ports.slice(0, limit)
      : ports;
  const rest = ports.slice(shown.length);
  return (
    <ul className="mt-0.5 flex min-w-0 flex-wrap gap-1 pl-4">
      {shown.map((p) => (
        <li
          key={`${p.proto}:${p.ip ?? ""}:${p.host ?? "i"}:${p.target}`}
          className="min-w-0"
        >
          <PortChip p={p} ctx={ctx} serviceId={serviceId} />
        </li>
      ))}
      {rest.length > 0 && (
        <li>
          <Tip
            content={
              <div className="flex flex-col gap-1">
                <div className="text-[10px] tracking-wide text-faint uppercase">
                  All {ports.length} ports
                </div>
                <ul className="flex flex-col gap-0.5">
                  {ports.map((p) => (
                    <li
                      key={`${p.proto}:${p.ip ?? ""}:${p.host ?? "i"}:${p.target}`}
                      className="font-mono text-[11px] tabular-nums break-all"
                    >
                      {mappingOf(p, ctx.host)}
                      {!p.host && (
                        <span className="ml-1 font-sans text-faint">
                          internal
                        </span>
                      )}
                    </li>
                  ))}
                </ul>
              </div>
            }
          >
            <button
              type="button"
              className={`${chip} text-muted`}
              aria-label={`${rest.length} more ports`}
            >
              +{rest.length}
            </button>
          </Tip>
        </li>
      )}
    </ul>
  );
}

export function PortChip({
  p,
  ctx,
  serviceId,
}: {
  p: Port;
  ctx: Ctx;
  serviceId: string;
}) {
  const mapping = mappingOf(p, ctx.host);
  const card = (
    <PortCard p={p} ctx={ctx} serviceId={serviceId} mapping={mapping} />
  );
  return (
    <Tip content={card}>
      <button
        type="button"
        className={`${chip} ${p.host ? "text-fg" : "text-faint"}`}
        aria-label={`Port ${mapping}`}
      >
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
