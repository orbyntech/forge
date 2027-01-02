// Jobs (design/plans/mockups/jobs.html): every change runs as a durable job.
// Server-side filters (kind, resource, who started it, since) with a cursor
// for older pages; the table filters the loaded rows further. Row → drawer
// with the step timeline, Retry (failed or cancelled) and Cancel (active).
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Loader2, Workflow } from "lucide-react";
import { useMemo, useState } from "react";

import { useMyCapabilities } from "../api/access";
import { useUsers } from "../api/hooks";
import { JOB_RESOURCE_KINDS, type JobsFilter, jobResourceRef, useJobsPage } from "../api/jobs";
import { usePrincipals } from "../api/principals";
import type { Job } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { CancelJobButton } from "../components/CancelJob";
import { JobDetail, RetryJobButton, TargetLink } from "../components/JobsDrawer";
import { KindIcon } from "../components/JobVisuals";
import { elapsed, isActive, isBackground, jobAction, jobTarget, jobTitle, useJobNames, useNow } from "../components/jobMeta";
import { Drawer, Input, Select, ago, duration, short, time } from "../components/ui";
import { type Column, DataTable } from "../components/ui/datatable";
import { FEmpty, PageHead, StatusBadge } from "../components/ui/forge";

const RANGES = [
  { key: "", label: "Any time", ms: 0 },
  { key: "1h", label: "Last hour", ms: 3_600_000 },
  { key: "24h", label: "Last 24 h", ms: 86_400_000 },
  { key: "7d", label: "Last 7 days", ms: 7 * 86_400_000 },
  { key: "30d", label: "Last 30 days", ms: 30 * 86_400_000 },
] as const;

/** Page filter state: the server filter plus the range key it came from. */
interface Ui {
  filter: JobsFilter;
  range: string;
  /** Typed resource id and its kind; applied as `<kind>:<id>` on Enter. */
  resource: string;
  resourceKind: string;
}

export function Jobs() {
  useCrumbs([{ label: "Jobs" }]);
  const [ui, setUi] = useState<Ui>({ filter: {}, range: "", resource: "", resourceKind: "service" });
  // `?id=` opens that job, so a job has a link of its own.
  const { id: open } = useSearch({ from: "/jobs" });
  const navigate = useNavigate();
  const setOpen = (id?: string) => void navigate({ to: "/jobs", search: { id }, replace: true });
  const patch = (p: Partial<Ui>) => setUi((u) => ({ ...u, ...p }));
  const setFilter = (p: Partial<JobsFilter>) => setUi((u) => ({ ...u, filter: { ...u.filter, ...p } }));
  const q = useJobsPage(ui.filter);
  // Only `user.manage` may list accounts; others get no "Started by" choices rather than a refused request
  const users = useUsers(useMyCapabilities().data?.users_manage === true);
  const names = useJobNames();
  const rows = useMemo(() => (q.data?.pages ?? []).flat(), [q.data]);
  const now = useNow(rows.some(isActive));

  const who = usePrincipals();
  const userName = (p: Job["principal"]) => who(p).name;
  const kinds = useMemo(() => [...new Set([...rows.map((j) => j.kind), ui.filter.kind ?? ""].filter(Boolean))].sort(), [rows, ui.filter.kind]);

  const columns: Column<Job>[] = [
    {
      id: "job",
      header: "Job",
      sort: (j) => jobAction(j, names),
      cell: (j) => (
        <span className="row" style={{ gap: 8, minWidth: 0 }}>
          <KindIcon job={j} />
          <span style={{ minWidth: 0 }}>
            <span className={`trunc ${isBackground(j) ? "muted" : "nm"}`} style={{ display: "block", maxWidth: 340 }} title={jobTitle(j, names)}>
              {jobAction(j, names)}
            </span>
            <span className="mono xs faint">
              {j.kind} · {short(j.id)}
            </span>
          </span>
        </span>
      ),
    },
    { id: "target", header: "Target", cell: (j) => <TargetLink target={jobTarget(j, names)} />, sort: (j) => jobTarget(j, names).label },
    { id: "status", header: "Status", sort: (j) => j.status, cell: (j) => <StatusBadge status={j.status === "running" ? "deploying" : j.status} label={j.status} /> },
    {
      id: "step",
      header: "Step",
      cell: (j) =>
        j.last_error ? (
          <span className={`mono xs trunc ${j.status === "failed" ? "t-bad" : "muted"}`} style={{ display: "block", maxWidth: 260 }} title={j.last_error}>
            {j.last_error}
          </span>
        ) : (
          <span className="sm muted">{isActive(j) ? `step ${j.current_step + 1}` : "—"}</span>
        ),
    },
    { id: "by", header: "Started by", cell: (j) => <span className="sm">{userName(j.principal)}</span>, sort: (j) => userName(j.principal) },
    { id: "started", header: "Started", sort: (j) => -j.created_at, cell: (j) => <span className="sm" title={time(j.created_at)}>{ago(j.created_at)}</span> },
    { id: "took", header: "Took", right: true, cell: (j) => <span className="mono xs">{duration(elapsed(j, now)) || "—"}</span> },
    {
      id: "attempts",
      header: "Attempts",
      hidden: true,
      right: true,
      cell: (j) => (
        <span className="mono xs">
          {Math.min((j.attempts || 0) + 1, Math.max(1, j.max_attempts || 1))}/{Math.max(1, j.max_attempts || 1)}
        </span>
      ),
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      cell: (j) => (
        <span className="row" style={{ gap: 2, justifyContent: "flex-end" }} onClick={(e) => e.stopPropagation()}>
          <RetryJobButton job={j} title={jobTitle(j, names)} compact onRetried={setOpen} />
          <CancelJobButton job={j} title={jobTitle(j, names)} compact />
        </span>
      ),
    },
  ];

  const filtered = !!(ui.filter.kind || ui.filter.principal || ui.filter.resource || ui.filter.since);

  return (
    <>
      <PageHead
        title="Jobs"
        sub="Every change runs as a durable job that resumes after a restart."
        info="Steps are persisted and re-authorized before each one runs, retried with backoff, and resumed after a server restart. Retry submits a failed or cancelled job again as a new job."
      />
      <DataTable
        rows={rows}
        rowKey={(j) => j.id}
        columns={columns}
        noun="jobs"
        storageKey="jobs"
        sort="-started"
        loading={q.isLoading}
        error={q.error}
        text={(j) => `${jobTitle(j, names)} ${jobTarget(j, names).label} ${j.kind} ${j.id} ${j.last_error ?? ""}`}
        placeholder="Search loaded jobs, targets, errors…"
        quick={{ get: (j) => j.status }}
        facets={[
          { label: "Kind", get: (j) => j.kind },
          { label: "Started by", get: (j) => userName(j.principal) },
        ]}
        onRow={(j) => setOpen(j.id)}
        tools={
          <>
            <div style={{ width: 170 }}>
              <Select aria-label="Kind (server filter)" value={ui.filter.kind ?? ""} onChange={(e) => setFilter({ kind: e.target.value || undefined })}>
                <option value="">Any kind</option>
                {kinds.map((k) => (
                  <option key={k} value={k}>
                    {k}
                  </option>
                ))}
              </Select>
            </div>
            <div style={{ width: 160 }}>
              <Select aria-label="Started by (server filter)" value={ui.filter.principal ?? ""} onChange={(e) => setFilter({ principal: e.target.value || undefined })}>
                <option value="">Anyone</option>
                {(Array.isArray(users.data) ? users.data : []).map((u) => (
                  <option key={u.id} value={`user:${u.id}`}>
                    {u.display_name || u.username || u.email || short(u.id)}
                  </option>
                ))}
              </Select>
            </div>
            <div style={{ width: 140 }}>
              <Select
                aria-label="Since (server filter)"
                value={ui.range}
                onChange={(e) => {
                  const r = RANGES.find((x) => x.key === e.target.value) ?? RANGES[0];
                  // Fixed when picked, so the query key stays stable.
                  setUi((u) => ({ ...u, range: r.key, filter: { ...u.filter, since: r.ms ? Date.now() - r.ms : undefined } }));
                }}
              >
                {RANGES.map((r) => (
                  <option key={r.key} value={r.key}>
                    {r.label}
                  </option>
                ))}
              </Select>
            </div>
            <form
              className="row"
              style={{ gap: 4 }}
              onSubmit={(e) => {
                e.preventDefault();
                setFilter({ resource: jobResourceRef(ui.resourceKind, ui.resource) });
              }}
            >
              <div style={{ width: 120 }}>
                <Select
                  aria-label="Resource kind (server filter)"
                  value={ui.resourceKind}
                  onChange={(e) => {
                    const kind = e.target.value;
                    // Re-apply an active resource filter under the new kind.
                    setUi((u) => ({ ...u, resourceKind: kind, filter: u.filter.resource ? { ...u.filter, resource: jobResourceRef(kind, u.resource) } : u.filter }));
                  }}
                >
                  {JOB_RESOURCE_KINDS.map((k) => (
                    <option key={k} value={k}>
                      {k}
                    </option>
                  ))}
                </Select>
              </div>
              <Input className="h-8 w-44 font-mono text-xs" aria-label="Resource id (server filter, Enter to apply)" placeholder={`${ui.resourceKind} id ↵`} value={ui.resource} onChange={(e) => patch({ resource: e.target.value })} />
            </form>
          </>
        }
        empty={
          <FEmpty icon={<Workflow className="i" />} title={filtered ? "No jobs match these filters" : "No jobs yet"}>
            {filtered ? "Change the kind, starter, resource or time range." : "Installs, deploys, updates and agent commands appear here as they run."}
          </FEmpty>
        }
      />
      {(q.hasNextPage || q.isFetchingNextPage) && (
        <div className="pager">
          <span className="muted sm">{rows.length} jobs loaded</span>
          <span className="grow" />
          <button type="button" className="btn sm" disabled={q.isFetchingNextPage} onClick={() => void q.fetchNextPage()}>
            {q.isFetchingNextPage && <Loader2 className="i animate-spin" />}
            Load older jobs
          </button>
        </div>
      )}
      <Drawer open={!!open} onOpenChange={(o) => !o && setOpen()} title="Job details" wide>
        {open && <JobDetail key={open} id={open} onOpenJob={setOpen} />}
      </Drawer>
    </>
  );
}
