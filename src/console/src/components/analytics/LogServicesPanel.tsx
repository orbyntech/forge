import { Link } from "@tanstack/react-router";
import { Trash2 } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../../api/access";
import { type AnalyticsStorage, type LogTarget, type ServiceLogs, useLogServices } from "../../api/analyticsQueries";
import { useWorkloads } from "../../api/explorer";
import { ago, bytes, IconButton, Meter, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { ClearLogsDialog } from "./ClearLogsDialog";
import { ExportLogs } from "./ExportLogs";
import { shortId } from "../../lib/shortId";

interface Clearing {
  target: LogTarget;
  /** Names the target in the dialog, e.g. "shop / prod / api". */
  name: string;
}

interface Row extends ServiceLogs {
  name: string;
  project: string;
  environment: string;
  kind: "Service" | "Removed service" | "No service";
  /** Name with its place. */
  full: string;
  /** Estimated size on disk. */
  size: number;
  /** Part of all log text, 0 to 1. */
  share: number;
  /** undefined while the services load. */
  target?: LogTarget;
}

const ALL: LogTarget = { kind: "all" };

/** The stored log events per service: search, filter, export and clear them. */
export function LogServicesPanel({ storage }: { storage?: AnalyticsStorage }) {
  const q = useLogServices();
  const w = useWorkloads();
  const canClearAll = useMyCapabilities().data?.analytics_configure === true;
  const [clearing, setClearing] = useState<Clearing>();
  const list = q.data ?? [];
  const text = list.reduce((n, s) => n + s.text_bytes, 0);
  const disk = storage?.groups.find((g) => g.kind === "logs")?.bytes ?? 0;

  const rows = list.map((s): Row => {
    const hit = w.rows.find((r) => r.s.id === s.service_id);
    const share = text ? s.text_bytes / text : 0;
    const base = { ...s, share, size: Math.round(share * disk), project: "", environment: "" };
    if (hit) {
      const [project, environment] = [hit.project.name, hit.env.name];
      return { ...base, name: hit.s.name, project, environment, kind: "Service", full: `${project} / ${environment} / ${hit.s.name}`, target: { kind: "service", id: hit.s.id } };
    }
    if (s.service_id === null) return { ...base, name: "No service", kind: "No service", full: "no service", target: { kind: "none" } };
    const id = shortId(s.service_id);
    // Until the services have loaded, none may be called removed.
    if (w.isLoading || w.error) return { ...base, name: id, kind: "Service", full: id };
    return { ...base, name: "Removed service", kind: "Removed service", full: `removed service ${id}`, target: { kind: "removed", id: s.service_id } };
  });

  const columns: Column<Row>[] = [
    {
      id: "service",
      header: "Service",
      sort: (r) => r.full,
      cell: (r) => (
        <span className="flex items-baseline gap-2 whitespace-nowrap" title={r.service_id ?? "Syslog and output of containers that belong to no service"}>
          {r.target?.kind === "service" ? (
            <Link to="/services/$serviceId" params={{ serviceId: r.target.id }} className="font-medium hover:text-accent">
              {r.name}
            </Link>
          ) : (
            <span className="text-muted">{r.name}</span>
          )}
          <span className="max-w-40 truncate text-2xs text-faint">{r.project ? `${r.project} / ${r.environment}` : r.kind === "Removed service" && r.service_id ? shortId(r.service_id) : ""}</span>
        </span>
      ),
    },
    { id: "lines", header: "Lines", right: true, sort: (r) => r.rows, cell: (r) => <span className="font-mono text-2xs tabular-nums">{r.rows.toLocaleString()}</span> },
    {
      id: "oldest",
      header: "Oldest",
      right: true,
      sort: (r) => r.oldest ?? 0,
      cell: (r) => (
        <span className="whitespace-nowrap text-muted" title={`${time(r.oldest)} to ${time(r.newest)}`}>
          {ago(r.oldest)}
        </span>
      ),
    },
    {
      id: "size",
      header: "Size",
      right: true,
      sort: (r) => r.text_bytes,
      cell: (r) => (
        <span className="flex items-center gap-2 font-mono text-2xs whitespace-nowrap tabular-nums" title={`${bytes(r.text_bytes)} of text before compression`}>
          <span className="min-w-14">~{bytes(r.size)}</span>
          <Meter value={r.share * 100} className="hidden h-1 w-12 2xl:block" role="img" aria-label={`${r.name}: share of the logs`} />
        </span>
      ),
    },
    {
      id: "actions",
      header: "",
      label: "Actions",
      right: true,
      width: "64px",
      cell: (r) => (
        <span className="flex justify-end gap-1">
          <ExportLogs target={r.target} name={r.full} className="size-6!" />
          <IconButton label={`Clear the logs of ${r.full}…`} className="size-6! hover:text-bad" disabled={!r.target} onClick={() => r.target && setClearing({ target: r.target, name: r.full })}>
            <Trash2 className="size-4" />
          </IconButton>
        </span>
      ),
    },
  ];

  return (
    <>
      <DataTable
        title="Logs by service"
        sub="The size on disk is estimated from each service's share of the log text."
        aside={
          list.length > 0 && (
            <span className="flex">
              <ExportLogs target={ALL} name="all services" />
              {canClearAll && (
                <IconButton label="Clear all logs…" className="hover:text-bad" onClick={() => setClearing({ target: ALL, name: "all services" })}>
                  <Trash2 className="size-4" />
                </IconButton>
              )}
            </span>
          )
        }
        rows={rows}
        rowKey={(r) => r.service_id ?? ""}
        columns={columns}
        text={(r) => `${r.full} ${r.service_id ?? ""}`}
        placeholder="Search services…"
        facets={[
          { label: "Project", get: (r) => r.project },
          { label: "Environment", get: (r) => r.environment },
          { label: "Kind", get: (r) => r.kind },
        ]}
        noun="services"
        sort="-size"
        dense
        loading={q.isPending}
        error={q.error}
        storageKey="analytics-log-services"
        empty={<p className="text-xs text-muted">No service logs are stored.</p>}
      />
      {clearing && <ClearLogsDialog {...clearing} dialect={storage?.dialect ?? "duckdb"} ready={!!storage} onClose={() => setClearing(undefined)} />}
    </>
  );
}
