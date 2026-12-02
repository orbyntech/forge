import { isStackService } from "../../stacks/StackBadge";
import { RowMenu } from "../../ui";
import { Runtime } from "./ContainerRuntime";
import { ServiceName } from "./ServiceRow";
import { Busy, HealthCell, StatusTags } from "./ServiceStatus";
import type { Ctx, Row } from "./types";

export function ServiceCard({ r, ctx }: { r: Row; ctx: Ctx }) {
  return (
    <div className="flex min-w-0 flex-col gap-2 rounded-md border border-line bg-panel p-2.5">
      <div className="flex min-w-0 items-start gap-2">
        <div className="min-w-0 flex-1">
          <ServiceName r={r} />
        </div>
        <Busy r={r} ctx={ctx} />
        <RowMenu
          actions={ctx.actionsFor(r)}
          label={`Actions for ${r.app.name}`}
        />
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
