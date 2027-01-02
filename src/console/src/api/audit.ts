// The audit log: filtered, cursor-paged entries, a histogram by outcome,
// the distinct action types and chain verification.

import { useInfiniteQuery, useMutation, useQuery } from "@tanstack/react-query";

import { useMyCapabilities } from "./access";
import { ApiError, get } from "./client";
import { useWorkspace } from "./hooks";

export const AUDIT_OUTCOMES = ["success", "denied", "failure"] as const;
export type AuditOutcome = (typeof AUDIT_OUTCOMES)[number];

export interface AuditEntry {
  seq: number;
  id: string;
  at: number;
  /** `user:<id>`, `agent:<server id>`, `token:<id>`, `system:forge`… */
  actor: string;
  action: string;
  /** `<kind>:<id>`, such as `server:<id>` or `platform:root`. */
  resource: string;
  workspace_id: string | null;
  outcome: AuditOutcome;
  details: Record<string, unknown>;
  prev_hash: string;
  hash: string;
  /** Client address of the HTTP request, when one was recorded (null for agents, jobs and older entries). */
  source_ip: string | null;
  /** Ed25519 signature over `hash`; empty when an older server leaves it out. */
  signature: string;
}

export interface AuditPage {
  entries: AuditEntry[];
  /** Pass as `before` for the next, older page; null on the last page. */
  next_cursor: number | null;
  /** Matching entries across all pages; first page only. */
  total?: number;
}

export interface AuditActionCount {
  action: string;
  count: number;
}

export interface AuditHistogramBucket {
  t: number;
  success: number;
  denied: number;
  failure: number;
}

export interface AuditHistogram {
  from: number;
  to: number;
  step_ms: number;
  buckets: AuditHistogramBucket[];
}

export interface VerifyReport {
  ok: boolean;
  entries_checked: number;
  head_hash: string | null;
  /** First failing sequence number and why. */
  first_invalid: [number, string] | null;
  /** The newest checkpoint outside the database; null before the first one and on older servers. */
  checkpoint: { seq: number; at: number } | null;
  /** Why the checkpoint copies in the second folder could not be read. */
  checkpoint_error: string | null;
}

/** Relative windows; the start is computed when the request runs, so "24 h" always means the last 24 hours. */
export const AUDIT_RANGES = [
  { key: "1h", label: "Last hour", ms: 3_600_000 },
  { key: "24h", label: "24 h", ms: 86_400_000 },
  { key: "7d", label: "7 days", ms: 7 * 86_400_000 },
  { key: "30d", label: "30 days", ms: 30 * 86_400_000 },
] as const;

/** What the audit page filters on (also its URL search). */
export interface AuditFilter {
  /** Free text over action, actor, resource and details. */
  q?: string;
  /** Action prefixes; an entry matches any of them. */
  actions?: string[];
  /** Substring of the actor: `user:<id>`, or a type prefix such as `agent:`. */
  actor?: string;
  outcome?: AuditOutcome;
  /** A key of `AUDIT_RANGES`, or undefined for a custom window (`since`/`until`) or all time. */
  range?: string;
  since?: number;
  until?: number;
}

/**
 * Which part of the log the user reads: the whole log (`workspace`
 * undefined) with platform `audit.read`, otherwise the current workspace's
 * entries only. Chain verification is platform-only.
 */
interface AuditScope {
  /** False until the capabilities (and, for a workspace view, the workspace) are known. */
  ready: boolean;
  /** Sent as `?workspace=`; undefined for the whole log. */
  workspace?: string;
  /** Platform `audit.read`: the whole log and chain verification. */
  platform: boolean;
}

/** The signed-in user's audit scope; see [`AuditScope`]. */
export function useAuditScope(): AuditScope {
  const caps = useMyCapabilities();
  const platform = caps.data?.audit_platform === true;
  const ws = useWorkspace();
  const workspace = platform ? undefined : ws.data?.id || undefined;
  return { ready: !!caps.data && (platform || !!workspace), workspace, platform };
}

export const auditKeys = {
  all: ["audit"] as const,
  entries: (f: AuditFilter, ws?: string) => ["audit", "entries", ws ?? "", ...filterKey(f)] as const,
  histogram: (f: AuditFilter, buckets: number, ws?: string) => ["audit", "histogram", ws ?? "", buckets, ...filterKey(f)] as const,
  actions: (ws?: string) => ["audit", "actions", ws ?? ""] as const,
};

function filterKey(f: AuditFilter) {
  return [f.q?.trim() ?? "", [...(f.actions ?? [])].sort().join(","), f.actor ?? "", f.outcome ?? "", f.range ?? "", f.since ?? 0, f.until ?? 0] as const;
}

/** Query string for the API; relative ranges resolve against the current time. */
function params(f: AuditFilter, extra: Record<string, string | number | undefined> = {}): string {
  const p = new URLSearchParams();
  const preset = AUDIT_RANGES.find((r) => r.key === f.range);
  if (preset) p.set("since", String(Date.now() - preset.ms));
  else {
    if (f.since) p.set("since", String(f.since));
    if (f.until) p.set("until", String(f.until));
  }
  if (f.q?.trim()) p.set("q", f.q.trim());
  if (f.actions?.length) p.set("action", f.actions.join(","));
  if (f.actor) p.set("actor", f.actor);
  if (f.outcome) p.set("outcome", f.outcome);
  for (const [k, v] of Object.entries(extra)) if (v !== undefined && v !== "") p.set(k, String(v));
  return p.toString();
}

const num = (v: unknown, d = 0) => (typeof v === "number" && Number.isFinite(v) ? v : d);
const str = (v: unknown) => (typeof v === "string" ? v : "");
const isOutcome = (v: unknown): v is AuditOutcome => typeof v === "string" && (AUDIT_OUTCOMES as readonly string[]).includes(v);

/** Defaults every field so a partial or older response cannot break the page. */
function normEntry(e: Partial<AuditEntry> | null | undefined): AuditEntry {
  return {
    seq: num(e?.seq),
    id: str(e?.id),
    at: num(e?.at),
    actor: str(e?.actor),
    action: str(e?.action),
    resource: str(e?.resource),
    workspace_id: typeof e?.workspace_id === "string" ? e.workspace_id : null,
    outcome: isOutcome(e?.outcome) ? e.outcome : "success",
    details: e?.details && typeof e.details === "object" && !Array.isArray(e.details) ? e.details : {},
    prev_hash: str(e?.prev_hash),
    hash: str(e?.hash),
    signature: str(e?.signature),
    source_ip: typeof e?.source_ip === "string" && e.source_ip ? e.source_ip : null,
  };
}

/** Most entries per request; the server caps `/audit/page` at 200. */
export const AUDIT_PAGE_SIZE = 100;

/** Matching entries, newest first; `fetchNextPage` loads older ones. `live` polls every 5 s. */
export function useAuditEntries(f: AuditFilter, scope: AuditScope, live = false) {
  return useInfiniteQuery({
    queryKey: auditKeys.entries(f, scope.workspace),
    enabled: scope.ready,
    initialPageParam: undefined as number | undefined,
    queryFn: async ({ pageParam }): Promise<AuditPage> => {
      const r = await get<Partial<AuditPage>>(`/api/v1/audit/page?${params(f, { workspace: scope.workspace, limit: AUDIT_PAGE_SIZE, before: pageParam, total: pageParam === undefined ? "true" : undefined })}`);
      return {
        entries: Array.isArray(r?.entries) ? r.entries.map(normEntry) : [],
        next_cursor: typeof r?.next_cursor === "number" ? r.next_cursor : null,
        total: typeof r?.total === "number" ? r.total : undefined,
      };
    },
    getNextPageParam: (last) => last.next_cursor ?? undefined,
    refetchInterval: live ? 5_000 : false,
    staleTime: 10_000,
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
  });
}

/**
 * Entries over time by outcome, with the page's filters. `null` when the
 * server predates `/audit/histogram` (404), so the page can say so instead
 * of failing.
 */
export function useAuditHistogram(f: AuditFilter, buckets: number, scope: AuditScope, live = false) {
  return useQuery({
    queryKey: auditKeys.histogram(f, buckets, scope.workspace),
    enabled: scope.ready,
    refetchInterval: live ? 10_000 : 60_000,
    staleTime: 10_000,
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    queryFn: async (): Promise<AuditHistogram | null> => {
      try {
        const r = await get<Partial<AuditHistogram>>(`/api/v1/audit/histogram?${params(f, { workspace: scope.workspace, buckets })}`);
        return {
          from: num(r?.from),
          to: num(r?.to),
          step_ms: num(r?.step_ms),
          buckets: Array.isArray(r?.buckets)
            ? r.buckets.map((b) => ({ t: num(b?.t), success: num(b?.success), denied: num(b?.denied), failure: num(b?.failure) }))
            : [],
        };
      } catch (e) {
        if (e instanceof ApiError && e.status === 404) return null;
        throw e;
      }
    },
  });
}

/** Distinct actions with counts, for the type filter. */
export const useAuditActions = (scope: AuditScope) =>
  useQuery({
    queryKey: auditKeys.actions(scope.workspace),
    enabled: scope.ready,
    queryFn: async () => {
      const r = await get<unknown>(`/api/v1/audit/actions${scope.workspace ? `?workspace=${encodeURIComponent(scope.workspace)}` : ""}`);
      return Array.isArray(r)
        ? r.flatMap((a: Partial<AuditActionCount> | null) => (a && typeof a.action === "string" ? [{ action: a.action, count: num(a.count) }] : []))
        : [];
    },
    retry: false,
    staleTime: 60_000,
  });

/** Walks the whole chain on the server (platform `audit.read` only); the result stays on the mutation. */
export const useVerifyAudit = () =>
  useMutation({
    mutationFn: async (): Promise<VerifyReport & { at: number }> => {
      const r = await get<Partial<VerifyReport>>("/api/v1/audit/verify");
      return {
        ok: r?.ok === true,
        entries_checked: num(r?.entries_checked),
        head_hash: typeof r?.head_hash === "string" ? r.head_hash : null,
        first_invalid: Array.isArray(r?.first_invalid) ? [num(r.first_invalid[0]), str(r.first_invalid[1])] : null,
        checkpoint: r?.checkpoint ? { seq: num(r.checkpoint.seq), at: num(r.checkpoint.at) } : null,
        checkpoint_error: str(r?.checkpoint_error) || null,
        at: Date.now(),
      };
    },
  });

/** Parses the `/audit` URL search into a filter; unknown values are dropped. */
export function parseAuditSearch(s: { q?: string; action?: string; actor?: string; outcome?: string; range?: string; since?: number; until?: number }): AuditFilter {
  const range = s.range === "all" || AUDIT_RANGES.some((r) => r.key === s.range) ? s.range : undefined;
  const custom = !range;
  return {
    q: s.q || undefined,
    actions: s.action ? s.action.split(",").filter(Boolean) : undefined,
    actor: s.actor || undefined,
    outcome: isOutcome(s.outcome) ? s.outcome : undefined,
    // No range and no custom window: the last 24 hours.
    range: range ?? (s.since || s.until ? undefined : "24h"),
    since: custom ? s.since : undefined,
    until: custom ? s.until : undefined,
  };
}

/** Export formats of `GET /audit/export`. */
type AuditExportFormat = "csv" | "ndjson";

/**
 * Same-origin link that downloads the entries matching `f` (capped at
 * 100 000 rows by the server). It carries only filters, never a secret, so
 * a plain authenticated GET through `<a href download>` is fine.
 */
export const auditExportHref = (f: AuditFilter, scope: AuditScope, format: AuditExportFormat) => `/api/v1/audit/export?${params(f, { workspace: scope.workspace, format })}`;
