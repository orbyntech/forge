import { Link } from "@tanstack/react-router";

import { isStackService } from "../../stacks/StackBadge";
import { RowMenu, Td, ago, time } from "../../ui";
import { Runtime } from "./ContainerRuntime";
import { Busy, HealthCell, StatusTags } from "./ServiceStatus";
import type { Ctx, Row } from "./types";

export function ServiceName({ r }: { r: Row }) {
  const a = r.app;
  return (
    <div className="min-w-0">
      <Link
        to="/services/$serviceId"
        params={{ serviceId: a.id }}
        className="block max-w-[240px] truncate text-[13px] font-medium hover:text-accent"
        title={a.name}
      >
        {a.name}
      </Link>
      <div className="flex items-center gap-1.5 text-[11px] text-faint">
        <span>{r.kind}</span>
        {isStackService(a) && a.spec?.service && (
          <span className="truncate font-mono">· {a.spec.service}</span>
        )}
        <span
          className="font-mono tabular-nums"
          title={time(r.inst.updated_at)}
        >
          · {ago(r.inst.updated_at)}
        </span>
      </div>
    </div>
  );
}

export function ServiceRow({
  r,
  ctx,
  rowProps,
}: {
  r: Row;
  ctx: Ctx;
  rowProps: object;
}) {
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
      <Td>
        {isStackService(r.app) ? (
          <span
            className="text-xs text-faint"
            title="Compose services have no Forge health checks"
          >
            —
          </span>
        ) : (
          <HealthCell appId={r.app.id} node={ctx.node} />
        )}
      </Td>
      <Td className="text-right whitespace-nowrap">
        <Busy r={r} ctx={ctx} />
        <RowMenu
          actions={ctx.actionsFor(r)}
          label={`Actions for ${r.app.name}`}
        />
      </Td>
    </tr>
  );
}
