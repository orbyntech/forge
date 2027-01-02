// Workload additions of the redesign (design/plans/ui-replacement.md, "API
// additions"): the deployments feed and its stats, environment settings,
// promote and redeploy, and the project colour palette. Every response is
// normalized so an older server (or a partial row) still renders; a missing
// endpoint surfaces as a query error, which the pages show as an error state.
import { useInfiniteQuery, useQueries, useQuery } from "@tanstack/react-query";

import { ApiError, api, get, post } from "./client";
import { deployKeys } from "./deployments";
import { fleetKeys, useAction } from "./hooks";
import { keys } from "./keys";
import type { Environment, Job, ServicesChange, ServicesPlan } from "./types";
import { shortId } from "../lib/shortId";

const enc = encodeURIComponent;
const str = (v: unknown, d = ""): string => (typeof v === "string" ? v : d);
const optStr = (v: unknown): string | null => (typeof v === "string" && v ? v : null);
const num = (v: unknown, d = 0): number => (typeof v === "number" && Number.isFinite(v) ? v : d);
const optNum = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const obj = (v: unknown): Record<string, unknown> => (v && typeof v === "object" ? (v as Record<string, unknown>) : {});

// ------------------------------------------------------------------ project colours

/** The palette names a project's `color` may take (server-side contract), with the theme token each maps to. */
export const PROJECT_COLORS = [
  { id: "blue", label: "Blue", token: "var(--color-accent)" },
  { id: "teal", label: "Teal", token: "var(--color-teal)" },
  { id: "green", label: "Green", token: "var(--color-ok)" },
  { id: "violet", label: "Violet", token: "var(--color-violet)" },
  { id: "indigo", label: "Indigo", token: "var(--color-indigo)" },
  { id: "orange", label: "Orange", token: "var(--color-orange)" },
  { id: "amber", label: "Amber", token: "var(--color-warn)" },
  { id: "red", label: "Red", token: "var(--color-bad)" },
] as const;

/** The CSS colour of a project: its palette entry, else one picked from its name so it stays stable. */
export function projectColor(p: { name?: string; color?: string | null } | null | undefined): string {
  const hit = PROJECT_COLORS.find((c) => c.id === p?.color);
  if (hit) return hit.token;
  const name = p?.name ?? "";
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0;
  return PROJECT_COLORS[h % PROJECT_COLORS.length]!.token;
}

// ------------------------------------------------------------------ deployments feed

/** What started a deploy (`source` of a feed row). */
type DeploySource = "release" | "manual" | "webhook" | "stack" | "tag_watch";

const SOURCES: readonly DeploySource[] = ["release", "manual", "webhook", "stack", "tag_watch"];

/** How each source reads in the console. */
export const DEPLOY_SOURCE_LABEL: Record<DeploySource, string> = {
  release: "Release",
  manual: "Manual",
  webhook: "Webhook",
  stack: "Stack",
  tag_watch: "Tag watch",
};

/**
 * One row of `GET /api/v1/deployments`, newest first: a release rollout or
 * any other deploy of a service or a stack. `service_id` is "" for a stack.
 */
export interface FeedDeployment {
  id: string;
  source: DeploySource;
  service_id: string;
  service_name: string;
  stack_id: string | null;
  /** The service's or stack's name (the id's start once deleted). */
  target_name: string;
  environment_id: string;
  project_id: string | null;
  status: string;
  /** Release rollouts only: `apply`, `rollback` or `auto_rollback`. */
  kind: string | null;
  release: string | null;
  /** The jobs a non-release deploy submitted, in order. */
  jobs: string[];
  principal: string | null;
  created_at: number;
  finished_at: number | null;
}

/** States of a deploy that is still under way. */
const ACTIVE_DEPLOY = new Set(["pending", "running", "paused", "awaiting_approval"]);

/** Whether a feed row is still under way. */
export const feedDeployActive = (d: Pick<FeedDeployment, "status">) => ACTIVE_DEPLOY.has(d.status);

/** Filter of the feed and the stats; every field optional. */
interface DeployFilter {
  project?: string;
  environment?: string;
  service?: string;
  since?: number;
  limit?: number;
}

function normFeedRow(x: unknown): FeedDeployment[] {
  const o = obj(x);
  if (typeof o.id !== "string") return [];
  // An older server has no `source`: every row was a release rollout.
  const source = SOURCES.find((v) => v === o.source) ?? "release";
  const stackId = optStr(o.stack_id);
  const serviceName = str(o.service_name) || shortId(str(o.service_id));
  const stackName = str(o.stack_name) || shortId(stackId ?? "");
  return [
    {
      id: o.id,
      source,
      service_id: str(o.service_id),
      service_name: serviceName || "—",
      stack_id: stackId,
      target_name: (stackId ? stackName : serviceName) || "—",
      environment_id: str(o.environment_id),
      project_id: optStr(o.project_id),
      status: str(o.status, "unknown") || "unknown",
      kind: optStr(o.kind),
      release: o.release == null ? null : String(o.release),
      jobs: arr(o.jobs).filter((j): j is string => typeof j === "string" && j !== ""),
      principal: optStr(o.principal),
      created_at: num(o.created_at),
      finished_at: optNum(o.finished_at),
    },
  ];
}

const qsOf = (f: Record<string, string | number | undefined>) => {
  const p = Object.entries(f).filter(([, v]) => v !== undefined && v !== "");
  return p.length ? `?${p.map(([k, v]) => `${k}=${enc(String(v))}`).join("&")}` : "";
};

/** The deployments feed (newest first); refreshes every 15 s, every 3 s while a deploy runs, and with every deploy. */
export const useDeploymentFeed = (f: DeployFilter, enabled = true) =>
  useQuery({
    queryKey: [...deployKeys.all, "feed", f.project ?? "", f.environment ?? "", f.service ?? "", f.since ?? 0, f.limit ?? 50] as const,
    enabled,
    queryFn: () =>
      get<unknown>(`/api/v1/deployments${qsOf({ project: f.project, environment: f.environment, service: f.service, since: f.since, limit: f.limit ?? 50 })}`).then((r) =>
        arr(Array.isArray(r) ? r : obj(r).items).flatMap(normFeedRow),
      ),
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    refetchInterval: (q) => ((q.state.data ?? []).some(feedDeployActive) ? 3_000 : 15_000),
    staleTime: 2_000,
  });

/** Rows per page of `useDeploymentPages`. */
const DEPLOY_PAGE = 8;

/** The deployments feed page by page, newest first; `fetchNextPage` loads older ones. Refreshes like `useDeploymentFeed`. */
export const useDeploymentPages = () =>
  useInfiniteQuery({
    queryKey: [...deployKeys.all, "feed-pages"] as const,
    initialPageParam: undefined as number | undefined,
    queryFn: ({ pageParam }) =>
      get<unknown>(`/api/v1/deployments${qsOf({ before: pageParam, limit: DEPLOY_PAGE })}`).then((r) => {
        const raw = arr(Array.isArray(r) ? r : obj(r).items);
        return { rows: raw.flatMap(normFeedRow), full: raw.length >= DEPLOY_PAGE };
      }),
    getNextPageParam: (last) => (last.full ? last.rows[last.rows.length - 1]?.created_at || undefined : undefined),
    refetchInterval: (q) => ((q.state.data?.pages ?? []).some((p) => p.rows.some(feedDeployActive)) ? 3_000 : 15_000),
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    staleTime: 2_000,
  });

/** One bucket of `GET /api/v1/deployments/stats`. */
export interface DeployBucket {
  t: number;
  total: number;
  failed: number;
  rolled_back: number;
}

/** Deploys per hour or day, oldest first. */
export const useDeploymentStats = (f: DeployFilter & { bucket?: "hour" | "day" }, enabled = true) =>
  useQuery({
    queryKey: [...deployKeys.all, "stats", f.project ?? "", f.environment ?? "", f.since ?? 0, f.bucket ?? "day"] as const,
    enabled,
    queryFn: (): Promise<DeployBucket[]> =>
      get<unknown>(`/api/v1/deployments/stats${qsOf({ project: f.project, environment: f.environment, since: f.since, bucket: f.bucket ?? "day" })}`).then((r) =>
        arr(obj(r).buckets)
          .map((b) => {
            const o = obj(b);
            return { t: num(o.t), total: num(o.total), failed: num(o.failed), rolled_back: num(o.rolled_back) };
          })
          .filter((b) => b.t > 0)
          .sort((a, b) => a.t - b.t),
      ),
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    refetchInterval: 60_000,
    staleTime: 30_000,
  });

/**
 * A non-release deploy's status from its jobs, as the server derives it:
 * running while one is queued or running, then failed, aborted (one was
 * cancelled) or succeeded. `fallback` (the feed's value) until jobs load.
 */
export function runStatus(jobs: readonly Pick<Job, "status">[], fallback: string): string {
  if (!jobs.length) return fallback;
  if (jobs.some((j) => j.status === "queued" || j.status === "running")) return "running";
  if (jobs.some((j) => j.status === "failed")) return "failed";
  if (jobs.some((j) => j.status === "cancelled")) return "aborted";
  return "succeeded";
}

const jobLive = (j?: Job) => !j || j.status === "queued" || j.status === "running";

/**
 * The jobs of a non-release deploy, in order, each polled every 2 s while
 * it runs (the same cache entries as `useJob`). `failed` lists ids whose
 * request failed.
 */
export function useDeployRunJobs(ids: readonly string[]) {
  return useQueries({
    queries: ids.map((id) => ({
      queryKey: keys.job(id),
      queryFn: () => get<Job>(`/api/v1/jobs/${enc(id)}`),
      refetchInterval: (q: { state: { data?: Job } }) => (jobLive(q.state.data) ? 2_000 : false),
    })),
    combine: (rs) => ({
      jobs: rs.flatMap((r) => (r.data && typeof r.data.id === "string" ? [r.data] : [])),
      pending: rs.some((r) => r.isPending),
      failed: rs.flatMap((r, i) => (r.isError ? [ids[i] ?? ""] : [])),
    }),
  });
}

// ------------------------------------------------------------------ environments

const ENV_KEYS = [fleetKeys.environments, fleetKeys.projects];

/** `PATCH /environments/{id}`: name, protected. Turning protection off asks for MFA step-up (server side). */
export const useUpdateEnvironment = () =>
  useAction(({ id, ...b }: { id: string; name?: string; protected?: boolean }) => api<Environment>("PATCH", `/api/v1/environments/${enc(id)}`, b), ENV_KEYS);

/** What promoting would change (dry run), or what it started. */
export interface PromoteResult {
  plan: ServicesPlan;
  job_id: string | null;
}

function normChange(x: unknown): ServicesChange[] {
  const o = obj(x);
  if (typeof o.service !== "string") return [];
  const list = (v: unknown) => arr(v).filter((s): s is string => typeof s === "string");
  const action = (["create", "update", "move", "remove", "unchanged"] as const).find((a) => a === o.action) ?? "unchanged";
  return [{ service: o.service, action, fields: list(o.fields), nodes: list(o.nodes), added_nodes: list(o.added_nodes), removed_nodes: list(o.removed_nodes), privileged: list(o.privileged), deploys: list(o.deploys) }];
}

/** `POST /environments/{id}/promote`: copy the `from` environment's services onto this one; `dry_run` only plans. */
export const usePromoteEnvironment = () =>
  useAction(
    ({ id, from, dry_run }: { id: string; from: string; dry_run: boolean }) =>
      post<unknown>(`/api/v1/environments/${enc(id)}/promote`, { from, dry_run }).then((r): PromoteResult => {
        const o = obj(r);
        const p = obj(o.plan);
        return { plan: { environment: str(p.environment), source: str(p.source), changes: arr(p.changes).flatMap(normChange) }, job_id: optStr(o.job_id) };
      }),
    [fleetKeys.services, fleetKeys.serviceAny, keys.jobs, deployKeys.all],
  );

/** A service the redeploy did not start, and why. */
interface RedeploySkip {
  service: string;
  reason: string;
}

/** What `POST /environments/{id}/redeploy` answers: the started jobs and the services it skipped. */
interface RedeployResult {
  job_ids: string[];
  skipped: RedeploySkip[];
}

/** `POST /environments/{id}/redeploy`: redeploys every service; returns the job ids and the skipped services. */
export const useRedeployEnvironment = () =>
  useAction(
    (id: string) =>
      post<unknown>(`/api/v1/environments/${enc(id)}/redeploy`).then((r): RedeployResult => {
        const o = obj(r);
        return {
          job_ids: arr(o.job_ids).filter((s): s is string => typeof s === "string"),
          skipped: arr(o.skipped).flatMap((x) => {
            const k = obj(x);
            const service = str(k.service);
            return service ? [{ service, reason: str(k.reason) || "skipped" }] : [];
          }),
        };
      }),
    [fleetKeys.services, fleetKeys.serviceAny, keys.jobs, deployKeys.all],
  );
