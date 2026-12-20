// The Jobs page: server-filtered, cursor-paged jobs (`GET /api/v1/jobs` with
// `kind`, `resource`, `principal`, `since` and `before`) and Retry
// (`POST /api/v1/jobs/{id}/retry`). Keys sit under `keys.jobs`, so the live
// events that refresh jobs refresh these pages too.

import { useInfiniteQuery } from "@tanstack/react-query";

import { ApiError, get, post } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";
import type { Job, JobStatus } from "./types";

/** Server-side filters of the Jobs page. Empty fields are left out of the request. */
export interface JobsFilter {
  status?: JobStatus;
  kind?: string;
  /** `<kind>:<id>` of the resource (build it with `jobResourceRef`); the server rejects a bare id. */
  resource?: string;
  /** `user:<id>` of who started it; the server accepts only users here. */
  principal?: string;
  /** Only jobs created at or after this time (ms). */
  since?: number;
}

/** Entity kinds the server's `resource` filter accepts (`EntityKind` in forge-core), most useful first. */
export const JOB_RESOURCE_KINDS = ["service", "server", "cluster", "environment", "project", "tenant", "workspace", "plugin", "installation", "certificate", "user", "job"] as const;

/**
 * The `<kind>:<id>` filter value for a typed id, or `undefined` when the id
 * is empty. A pasted full reference with a known kind (`server:…`) is kept.
 */
export function jobResourceRef(kind: string, id: string): string | undefined {
  const v = id.trim();
  if (!v) return undefined;
  const at = v.indexOf(":");
  if (at > 0 && at < v.length - 1 && (JOB_RESOURCE_KINDS as readonly string[]).includes(v.slice(0, at))) return v;
  return `${kind}:${v}`;
}

/** Jobs per request; the server clamps `limit` to 1..500. */
const JOBS_PAGE = 100;

const jobPageKeys = {
  page: (f: JobsFilter) => [...keys.jobs, "page", f.status ?? "", f.kind ?? "", f.resource ?? "", f.principal ?? "", f.since ?? 0] as const,
};

const isJob = (j: unknown): j is Job => !!j && typeof j === "object" && typeof (j as Job).id === "string";

/** Defaults the fields the page reads, so a partial row cannot break it. */
function normJob(j: Job): Job {
  return {
    ...j,
    kind: typeof j.kind === "string" ? j.kind : "",
    attempts: typeof j.attempts === "number" ? j.attempts : 0,
    max_attempts: typeof j.max_attempts === "number" ? j.max_attempts : 1,
    resource: j.resource && typeof j.resource === "object" ? j.resource : { kind: "", id: "" },
    principal: j.principal && typeof j.principal === "object" ? j.principal : { type: "", id: "" },
    payload: j.payload && typeof j.payload === "object" ? j.payload : {},
    state: j.state && typeof j.state === "object" ? j.state : {},
    last_error: typeof j.last_error === "string" ? j.last_error : null,
    created_at: typeof j.created_at === "number" ? j.created_at : 0,
    updated_at: typeof j.updated_at === "number" ? j.updated_at : 0,
  };
}

/**
 * Jobs matching the filter, newest first; `fetchNextPage` loads older ones
 * (the cursor is the last row's `created_at:id`, so jobs of the same
 * millisecond are neither skipped nor repeated). Polls while one is active.
 * The server fills each page with jobs the caller can view; older pages are
 * still offered until one comes back empty.
 */
export function useJobsPage(f: JobsFilter) {
  return useInfiniteQuery({
    queryKey: jobPageKeys.page(f),
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }): Promise<Job[]> => {
      const p = new URLSearchParams({ limit: String(JOBS_PAGE) });
      if (f.status) p.set("status", f.status);
      if (f.kind) p.set("kind", f.kind);
      if (f.resource) p.set("resource", f.resource);
      if (f.principal) p.set("principal", f.principal);
      if (f.since) p.set("since", String(f.since));
      if (pageParam) p.set("before", pageParam);
      const r = await get<unknown>(`/api/v1/jobs?${p}`);
      return Array.isArray(r) ? r.filter(isJob).map(normJob) : [];
    },
    getNextPageParam: (last) => {
      const end = last[last.length - 1];
      return end && end.created_at && end.id ? `${end.created_at}:${end.id}` : undefined;
    },
    refetchInterval: (q) => ((q.state.data?.pages ?? []).some((pg) => pg.some((j) => j.status === "queued" || j.status === "running")) ? 5_000 : 30_000),
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    staleTime: 5_000,
  });
}

/** Whether Retry applies: a finished job that failed or was cancelled. */
export const canRetryJob = (j: Pick<Job, "status"> | undefined) => !!j && (j.status === "failed" || j.status === "cancelled");

/** Re-submits a failed or cancelled job with the same kind and input; answers with the new job. */
export const useRetryJob = () => useAction((id: string) => post<Partial<Job>>(`/api/v1/jobs/${encodeURIComponent(id)}/retry`).then((j) => ({ id: typeof j?.id === "string" ? j.id : "" })), [keys.jobs, keys.jobAll]);
