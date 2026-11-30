import { ChevronDown, ChevronRight, Play, RotateCw, Square } from "lucide-react";
import { Fragment, useState } from "react";

import type { ContainerSummary } from "../../api/hooks";
import { Badge, RowMenu, type RowAction, Status, Table, Td } from "../ui";
import type { ComposeProject } from "./composeProjects";

/** A bulk action over every container of a project. */
export type ComposeBulkOp = "start" | "stop" | "restart";

/** Compose projects started outside Forge: one expandable row each, with the per-container actions. */
export function ComposeProjectTable({
  projects,
  actionsFor,
  onBulk,
  busy,
}: {
  projects: ComposeProject[];
  actionsFor: (c: ContainerSummary) => RowAction[];
  onBulk: (op: ComposeBulkOp, p: ComposeProject) => void;
  busy: boolean;
}) {
  const [open, setOpen] = useState<Set<string>>(new Set());
  const toggle = (name: string) =>
    setOpen((s) => {
      const n = new Set(s);
      if (n.has(name)) n.delete(name);
      else n.add(name);
      return n;
    });

  return (
    <Table head={["Project", "Status", "Services", "Working directory", ""]}>
      {projects.map((p) => {
        const expanded = open.has(p.name);
        const wait = busy ? "Another container action is running" : undefined;
        const bulk: RowAction[] = [
          {
            label: "Start all",
            icon: Play,
            tone: "ok",
            disabled: busy || p.running === p.containers.length,
            hint: wait,
            onSelect: () => onBulk("start", p),
          },
          {
            label: "Stop all",
            icon: Square,
            tone: "bad",
            disabled: busy || p.running === 0,
            hint: wait,
            onSelect: () => onBulk("stop", p),
          },
          {
            label: "Restart all",
            icon: RotateCw,
            tone: "warn",
            disabled: busy,
            hint: wait,
            onSelect: () => onBulk("restart", p),
          },
        ];
        return (
          <Fragment key={p.name}>
            <tr className="hover:bg-panel-2/60">
              <Td className="max-w-[260px]">
                <button className="flex min-w-0 items-center gap-1.5 font-medium hover:text-accent" onClick={() => toggle(p.name)} aria-expanded={expanded}>
                  {expanded ? <ChevronDown className="size-3.5 shrink-0" /> : <ChevronRight className="size-3.5 shrink-0" />}
                  <span className="truncate" title={p.name}>
                    {p.name}
                  </span>
                </button>
                <span className="ml-5">
                  <Badge>not managed by Forge</Badge>
                </span>
              </Td>
              <Td>
                <Status value={p.running === p.containers.length ? "online" : p.running === 0 ? "offline" : "degraded"} />
                <div className="font-mono text-xs text-faint tabular-nums">
                  {p.running}/{p.containers.length} running
                </div>
              </Td>
              <Td className="max-w-[240px] truncate text-xs text-muted" title={p.services.join(", ")}>
                {p.services.join(", ") || "—"}
              </Td>
              <Td className="max-w-[260px] truncate font-mono text-[11px] text-muted" title={p.configFiles ?? p.workingDir}>
                {p.workingDir ?? "—"}
              </Td>
              <Td className="text-right">
                <RowMenu actions={bulk} label={`Actions for ${p.name}`} />
              </Td>
            </tr>
            {expanded &&
              p.containers.map((c) => (
                <tr key={c.id} className="bg-panel-2/30">
                  <Td className="max-w-[260px] pl-9">
                    <span className="block truncate text-[13px]" title={c.name}>
                      {c.name}
                    </span>
                  </Td>
                  <Td>
                    <Status value={c.state === "running" ? "online" : c.state === "exited" ? "offline" : c.state} />
                  </Td>
                  <Td className="text-xs text-muted">{c.labels?.["com.docker.compose.service"] ?? "—"}</Td>
                  <Td className="max-w-[260px] truncate text-xs text-muted" title={c.image}>
                    {c.image}
                  </Td>
                  <Td className="text-right">
                    <RowMenu actions={actionsFor(c)} label={`Actions for ${c.name}`} />
                  </Td>
                </tr>
              ))}
          </Fragment>
        );
      })}
    </Table>
  );
}
