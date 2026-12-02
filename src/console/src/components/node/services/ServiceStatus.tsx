import { Loader2 } from "lucide-react";

import { ApiError } from "../../../api/client";
import { useServiceHealth } from "../../../api/hooks";
import type { Server, ServiceInstance } from "../../../api/types";
import { InstanceHealthBadge } from "../../health/InstanceHealth";
import { liveState, type LiveState } from "../../InstanceState";
import { Tag, time } from "../../ui";
import { useSeen } from "./hooks/useNodeRuntime";
import type { Ctx, Row } from "./types";

export const deployTone = (
  s: string,
): "ok" | "bad" | "warn" | "accent" | "muted" =>
  s === "deployed"
    ? "ok"
    : s === "failed" || s === "stranded"
      ? "bad"
      : s === "drifted"
        ? "warn"
        : s.endsWith("ing")
          ? "accent"
          : "muted";

/** Role + live state as one status: active shows what actually runs; standby and disabled say so. */
export function runStatus(i: ServiceInstance, node: Server): LiveState {
  const role = String(i.role ?? "");
  if (role === "disabled")
    return {
      kind: "stopped",
      label: "disabled",
      tone: "muted",
      why: "Placement disabled: Forge doesn't run it here",
    };
  const live = liveState(i, node);
  if (role === "standby" && live.kind !== "running")
    return {
      kind: live.kind,
      label: "standby",
      tone: "muted",
      why: `Standby placement; takes over when the active one fails (${live.why})`,
    };
  if (i.desired === "stopped" && live.kind === "stopped")
    return {
      ...live,
      why: "Stopped on purpose; Forge keeps it stopped until you start it",
    };
  return live;
}

export function StatusTags({
  r,
  node,
  stacked,
}: {
  r: Row;
  node: Server;
  stacked?: boolean;
}) {
  const s = runStatus(r.inst, node);
  const i = r.inst;
  return (
    <div
      className={`flex min-w-0 gap-1 ${stacked ? "flex-col items-start" : "flex-wrap items-center"}`}
    >
      <Tag label="state" tone={s.tone} title={s.why}>
        {s.label}
      </Tag>
      <Tag
        label="deploy"
        tone={deployTone(i.status ?? "")}
        title={`Updated ${time(i.updated_at)}${i.deployed_release ? ` · release ${i.deployed_release}` : ""}`}
      >
        {i.status || "—"}
      </Tag>
      {i.last_error && (
        <span
          className="block max-w-[240px] truncate text-[11px] text-bad"
          title={i.last_error}
        >
          {i.last_error}
        </span>
      )}
    </div>
  );
}

export function Busy({ r, ctx }: { r: Row; ctx: Ctx }) {
  return ctx.busy?.startsWith(`${r.app.id}:`) ? (
    <Loader2
      className="mr-1 inline size-3.5 animate-spin text-muted"
      aria-label="Working"
    />
  ) : null;
}

/** Health of one app on this node, fetched only once it scrolls into view (one request per app). */
export function HealthCell({ appId, node }: { appId: string; node: Server }) {
  const [ref, seen] = useSeen<HTMLSpanElement>();
  const q = useServiceHealth(appId, { enabled: seen, live: true });
  const name = node.display_name ?? node.hostname;
  const list = Array.isArray(q.data?.instances) ? q.data.instances : [];
  return (
    <span ref={ref} className="inline-flex">
      {q.data ? (
        <InstanceHealthBadge
          health={list.find((h) => h.server_id === node.id)}
          nodeName={name}
        />
      ) : q.isError ? (
        <span
          className="text-xs text-faint"
          title={
            q.error instanceof ApiError && q.error.status === 404
              ? "This server doesn't report health"
              : q.error instanceof ApiError && q.error.status === 403
                ? "Needs health.view on this service"
                : "Couldn't load health"
          }
        >
          —
        </span>
      ) : (
        <span className="text-xs text-faint" aria-label="Loading health">
          …
        </span>
      )}
    </span>
  );
}
