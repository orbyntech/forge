// Log events from the analytics database: service events (Seq/CLEF ingest)
// and container stdout/stderr collected by the nodes.

import { type InfiniteData, keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";

import { analyticsUnavailable } from "./analytics";
import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import type { PropertyFacet } from "../lib/logSuggest";
import { addCondition } from "../lib/logQuery";

const enc = encodeURIComponent;

export const LOG_LEVELS = ["Verbose", "Debug", "Information", "Warning", "Error", "Fatal"] as const;
export type LogLevel = (typeof LOG_LEVELS)[number];

export const LOG_SOURCES = ["ingest", "container", "journal", "file", "syslog", "gelf"] as const;
/** `ingest`: sent by a service; `container`: collected from Docker on the node. */
export type LogSource = (typeof LOG_SOURCES)[number];
export type LogStream = "stdout" | "stderr";

export interface LogEvent {
  id: string;
  /** `null` for a container line that belongs to no service. */
  service_id: string | null;
  /** Service name; `null` with `service_id`. */
  service: string | null;
  /** The service's environment (names repeat across projects); `null` with `service_id` or from an older server. */
  environment_id: string | null;
  source: LogSource;
  /** Container lines: short id, name, stack and stream; `null` otherwise. */
  container_id: string | null;
  container_name: string | null;
  stack: string | null;
  stream: LogStream | null;
  ts: number;
  node_ts: number | null;
  ingest_ts: number;
  level: LogLevel;
  /** What the application calls the level, when it is not one of the six; `level` is the nearest one. */
  level_name?: string | null;
  message: string;
  message_template: string;
  exception: string | null;
  trace_id: string | null;
  span_id: string | null;
  /** 8 hex chars. */
  event_type: string;
  properties: Record<string, unknown>;
  /** Node that sent the event; null when Forge could not tell (older events, or no MachineName/Node/Host property). */
  server_id: string | null;
  /** That node's display name; null when unknown. */
  node: string | null;
}

export interface LogPage {
  events: LogEvent[];
  /** Cursor for older events (`before`); null at the end of the log. */
  next: string | null;
  /** Cursor of the newest event in this page (`after` for the live tail). */
  newest: string | null;
  /** Set on pages prepended by the live tail: when they arrived (client clock). */
  arrived?: number;
}

export interface LogHistogram {
  from: number;
  to: number;
  step_ms: number;
  buckets: { t: number; counts: Partial<Record<LogLevel, number>> }[];
}

export interface LogKey {
  id: string;
  service_id: string;
  name: string;
  prefix: string;
  created_at: number;
  last_used_at: number | null;
  /** Made by Forge for a service that injects its log key; revoke it to rotate. */
  managed?: boolean;
}

export interface CreatedLogKey {
  key: LogKey;
  /** Shown once; never stored by the console. */
  token: string;
}

/** What the log console filters on (also the `/logs` URL search). */
export interface LogFilter {
  /** Whole services (every node, including events with no known node). */
  services?: string[];
  /** Single nodes of services, as `serviceId:serverId`. OR'ed with `services`. */
  instances?: string[];
  /** Only events from these nodes. */
  nodes?: string[];
  /** A container name, or a prefix of its id. */
  container?: string;
  /** Stack name (`<environment>/<stack>`, or a compose project). */
  stack?: string;
  source?: LogSource;
  levels?: LogLevel[];
  q?: string;
  /** The time range: one of {@link LOG_RANGES}, back from now… */
  range?: LogRange;
  /** …or a fixed start and end, epoch ms; either may be open. Not part of a signal. */
  from?: number;
  to?: number;
}

const MINUTE = 60_000;
/** The relative time ranges, as in the URL. */
export const LOG_RANGES = ["15m", "1h", "6h", "24h", "7d"] as const;
export type LogRange = (typeof LOG_RANGES)[number];
const RANGE_MS: Record<LogRange, number> = { "15m": 15 * MINUTE, "1h": 60 * MINUTE, "6h": 360 * MINUTE, "24h": 1440 * MINUTE, "7d": 7 * 1440 * MINUTE };

/** The window a filter selects now. */
const windowOf = (f: LogFilter) => (f.range ? { from: Date.now() - RANGE_MS[f.range], to: undefined } : { from: f.from, to: f.to });

/** Order-independent key parts, so the same selection in another order hits the same cache. */
function filterKey(f: LogFilter) {
  const sorted = (v?: string[]) => [...(v ?? [])].sort().join(",");
  return [sorted(f.services), sorted(f.instances), sorted(f.nodes), f.container ?? "", f.stack ?? "", f.source ?? "", (f.levels ?? []).join(","), f.q ?? "", f.range ?? "", f.from ?? 0, f.to ?? 0] as const;
}

export const logKeys = {
  all: ["logs"] as const,
  events: (f: LogFilter) => ["logs", "events", ...filterKey(f)] as const,
  tail: (f: LogFilter) => ["logs", "tail", ...filterKey(f)] as const,
  properties: (f: LogFilter) => ["logs", "properties", ...filterKey({ ...f, q: undefined })] as const,
  around: (e: LogEvent, f: LogFilter, newer: number, older: number) => ["logs", "around", e.id, newer, older, ...filterKey(f)] as const,
  values: (f: LogFilter, name: string) => ["logs", "values", name, ...filterKey(f)] as const,
  histogram: (f: LogFilter) => ["logs", "histogram", ...filterKey(f)] as const,
  ingestKeys: (app: string) => ["logs", "keys", app] as const,
  store: (app: string) => ["logs", "store", app] as const,
  signals: () => ["logs", "signals"] as const,
};

function params(f: LogFilter, extra: Record<string, string | number | undefined> = {}): string {
  const p = new URLSearchParams();
  if (f.services?.length) p.set("services", f.services.join(","));
  if (f.instances?.length) p.set("instances", f.instances.join(","));
  if (f.nodes?.length) p.set("node", f.nodes.join(","));
  if (f.container) p.set("container", f.container);
  if (f.stack) p.set("stack", f.stack);
  if (f.source) p.set("source", f.source);
  if (f.levels?.length) p.set("levels", f.levels.join(","));
  if (f.q?.trim()) {
    p.set("q", f.q.trim());
    // Dates in the search without an offset mean this browser's clock.
    p.set("utc_offset", String(-new Date().getTimezoneOffset()));
  }
  const { from, to } = windowOf(f);
  if (from) p.set("from", String(from));
  if (to) p.set("to", String(to));
  for (const [k, v] of Object.entries(extra)) if (v !== undefined && v !== "") p.set(k, String(v));
  const s = p.toString();
  return s ? `?${s}` : "";
}

const optStr = (v: unknown): string | null => (typeof v === "string" && v ? v : null);
const isLevel = (v: unknown): v is LogLevel => typeof v === "string" && (LOG_LEVELS as readonly string[]).includes(v);

/** Defaults every field so an older or partial response cannot break the page. */
function normEvent(e: Partial<LogEvent>): LogEvent {
  return {
    id: String(e.id ?? ""),
    service_id: optStr(e.service_id),
    service: optStr(e.service),
    environment_id: optStr(e.environment_id),
    source: (LOG_SOURCES as readonly string[]).includes(String(e.source)) ? (e.source as LogSource) : "ingest",
    container_id: optStr(e.container_id),
    container_name: optStr(e.container_name),
    stack: optStr(e.stack),
    stream: e.stream === "stdout" || e.stream === "stderr" ? e.stream : null,
    ts: typeof e.ts === "number" ? e.ts : (e.ingest_ts ?? 0),
    node_ts: e.node_ts ?? null,
    ingest_ts: e.ingest_ts ?? 0,
    level: isLevel(e.level) ? e.level : "Information",
    level_name: typeof e.level_name === "string" ? e.level_name : null,
    message: e.message ?? e.message_template ?? "",
    message_template: e.message_template ?? "",
    exception: e.exception ?? null,
    trace_id: e.trace_id ?? null,
    span_id: e.span_id ?? null,
    event_type: e.event_type ?? "",
    properties: e.properties && typeof e.properties === "object" ? e.properties : {},
    server_id: typeof e.server_id === "string" && e.server_id ? e.server_id : null,
    node: typeof e.node === "string" && e.node ? e.node : null,
  };
}

async function fetchPage(f: LogFilter, cursor: { before?: string; after?: string }, limit = 100): Promise<LogPage> {
  const r = await get<Partial<LogPage>>(`/api/v1/logs${params(f, { ...cursor, limit })}`);
  return {
    events: Array.isArray(r?.events) ? r.events.map(normEvent) : [],
    next: r?.next ?? null,
    newest: r?.newest ?? null,
  };
}

/** A refused search (4xx) fails the same way again, so its message shows at once. */
const refused = (e: unknown) => e instanceof ApiError && e.status >= 400 && e.status < 500;
const retry = (n: number, e: unknown) => !analyticsUnavailable(e) && !refused(e) && n < 2;

/** The event stream, newest first; `fetchNextPage` loads older events. */
export function useLogEvents(f: LogFilter) {
  return useInfiniteQuery({
    queryKey: logKeys.events(f),
    initialPageParam: undefined as string | undefined,
    queryFn: ({ pageParam }) => fetchPage(f, { before: pageParam }),
    getNextPageParam: (last) => last.next ?? undefined,
    // The live tail prepends pages; a background refetch would reset them.
    staleTime: Infinity,
    refetchOnWindowFocus: false,
    retry,
  });
}

const TAIL_MS = 2_000;
const TAIL_MAX_MS = 10_000;
/** Empty polls in a row before the tail slows down. */
const TAIL_PATIENCE = 5;

/** The wait before the next poll after `empty` polls in a row without a new event: 2 s, then 2 s more each time, up to 10 s. */
export const tailDelay = (empty: number) => Math.min(TAIL_MAX_MS, TAIL_MS * (1 + Math.max(0, empty - TAIL_PATIENCE + 1)));

/**
 * Live tail: while `on`, polls for events newer than the newest one shown
 * and prepends them to the stream's cache (newest stays on top). It polls
 * every 2 s, slows down while nothing new arrives (`tailDelay`) and is back
 * at 2 s with the next event. The polling stops on unmount or when `on`
 * turns false. `data` is the number of empty polls in a row.
 */
export function useLogTail(f: LogFilter, on: boolean) {
  const qc = useQueryClient();
  return useQuery({
    queryKey: logKeys.tail(f),
    enabled: on,
    refetchInterval: (q) => (on ? tailDelay(q.state.data ?? 0) : false),
    refetchIntervalInBackground: false,
    gcTime: 0,
    retry,
    queryFn: async (): Promise<number> => {
      const key = logKeys.events(f);
      const cur = qc.getQueryData<InfiniteData<LogPage, string | undefined>>(key);
      const newest = cur?.pages.find((p) => p.newest)?.newest ?? undefined;
      const page = await fetchPage(f, newest ? { after: newest } : {}, 500);
      if (!page.events.length) return (qc.getQueryData<number>(logKeys.tail(f)) ?? 0) + 1;
      qc.setQueryData<InfiniteData<LogPage, string | undefined>>(key, (old) => {
        if (!old) return old;
        const seen = new Set(old.pages.flatMap((p) => p.events.map((e) => e.id)));
        const events = page.events.filter((e) => !seen.has(e.id));
        if (!events.length) return old;
        // `next: null` keeps paging driven by the last (oldest) page.
        return { pages: [{ events, next: null, newest: page.newest, arrived: Date.now() }, ...old.pages], pageParams: [undefined, ...old.pageParams] };
      });
      return 0;
    },
  });
}

/** The longest window the server draws a chart of. */
const MAX_CHART_MS = 31 * 1440 * MINUTE;

/** `f` with its window cut to what a chart can show: the end of it, or the last 24 hours without a start. */
function chartFilter(f: LogFilter): LogFilter {
  if (f.range || !f.from) return f;
  return { ...f, from: Math.max(f.from, (f.to ?? Date.now()) - MAX_CHART_MS) };
}

/** What recent events offer for suggestions: their properties, and level names of the applications' own. */
interface LogProperties {
  properties: PropertyFacet[];
  levels: string[];
}

/** The properties of recent events that match every filter but the search text, for suggestions; none when they cannot be read. */
export function useLogProperties(f: LogFilter, on: boolean) {
  return useQuery({
    queryKey: logKeys.properties(f),
    enabled: on,
    staleTime: 60_000,
    placeholderData: (prev: LogProperties | undefined) => prev,
    retry: false,
    queryFn: async (): Promise<LogProperties> => {
      const r = await get<{ properties?: Partial<PropertyFacet>[]; levels?: { value?: string }[] }>(`/api/v1/logs/properties${params({ ...f, q: undefined })}`);
      return {
        properties: (Array.isArray(r?.properties) ? r.properties : []).map((p) => ({ name: String(p.name ?? ""), kind: p.kind ?? "text", count: p.count ?? 0, values: Array.isArray(p.values) ? p.values : [] })),
        levels: (Array.isArray(r?.levels) ? r.levels : []).flatMap((l) => (typeof l.value === "string" ? [l.value] : [])),
      };
    },
  });
}

/** One value of a name and the events that have it. */
interface TopValue {
  value: string;
  count: number;
  /** Longer than what is shown, so it cannot be searched for. */
  cut: boolean;
}

interface TopValues {
  /** Events that have a value, and events without one. */
  events: number;
  missing: number;
  /** How many different values there are. */
  distinct: number;
  values: TopValue[];
}

/** The most frequent values of a property or built-in name in the events the filter selects. */
export function useTopValues(f: LogFilter, name: string) {
  return useQuery({
    queryKey: logKeys.values(f, name),
    staleTime: 30_000,
    retry,
    queryFn: async (): Promise<TopValues> => {
      const r = await get<Partial<TopValues>>(`/api/v1/logs/values${params(f, { name, limit: 10 })}`);
      return {
        events: r?.events ?? 0,
        missing: r?.missing ?? 0,
        distinct: r?.distinct ?? 0,
        values: (Array.isArray(r?.values) ? r.values : []).map((v) => ({ value: String(v?.value ?? ""), count: v?.count ?? 0, cut: v?.cut === true })),
      };
    },
  });
}

/** The most events one export file holds; the server's limit. */
export const MAX_EXPORT_EVENTS = 100_000;

/** The download link for every event the filter selects now, newest first. */
export const logExportHref = (f: LogFilter, format: "csv" | "ndjson") => `/api/v1/logs/export${params(f, { format })}`;

/** The cursor of an event, as the server writes it. */
const cursorOf = (e: LogEvent) => `${e.ts}_${e.id.replace(/-/g, "")}`;
/** How far from an event its neighbours are looked for. */
export const AROUND_MS = 24 * 60 * MINUTE;

/** The events just after and just before `e` among those `scope` selects, newest first. */
export function useEventsAround(e: LogEvent, scope: LogFilter, newer: number, older: number) {
  return useQuery({
    queryKey: logKeys.around(e, scope, newer, older),
    staleTime: 60_000,
    placeholderData: keepPreviousData,
    retry,
    queryFn: async () => {
      const at = cursorOf(e);
      const [after, before] = await Promise.all([
        fetchPage({ ...scope, from: e.ts, to: e.ts + AROUND_MS }, { after: at }, newer),
        fetchPage({ ...scope, from: e.ts - AROUND_MS, to: e.ts + 1 }, { before: at }, older),
      ]);
      return { newer: after.events, older: before.events };
    },
  });
}

/** Counts per level over the window (default the last 24 hours). */
export function useLogHistogram(f: LogFilter, live = false) {
  return useQuery({
    queryKey: logKeys.histogram(f),
    refetchInterval: live ? 10_000 : 60_000,
    retry,
    queryFn: async (): Promise<LogHistogram> => {
      const r = await get<Partial<LogHistogram>>(`/api/v1/logs/histogram${params(chartFilter(f))}`);
      return {
        from: r?.from ?? 0,
        to: r?.to ?? 0,
        step_ms: r?.step_ms ?? 0,
        buckets: Array.isArray(r?.buckets) ? r.buckets.map((b) => ({ t: b?.t ?? 0, counts: b?.counts ?? {} })) : [],
      };
    },
  });
}

/**
 * Why the log store cannot take this service's events (analytics off, or
 * the worker binary missing on the server), or `undefined` when it answers.
 * Keys live in the control-plane database and list fine either way, so this
 * reads the service's newest event to find out. Other errors count as
 * available: the keys panel is not the place to report them.
 */
export function useLogStoreUnavailable(app: string): string | undefined {
  const q = useQuery({
    queryKey: logKeys.store(app),
    retry,
    staleTime: 60_000,
    queryFn: () => fetchPage({ services: [app] }, {}, 1),
  });
  return analyticsUnavailable(q.error);
}

export function useLogIngestKeys(app: string) {
  return useQuery({
    queryKey: logKeys.ingestKeys(app),
    retry,
    queryFn: async () => {
      const r = await get<LogKey[]>(`/api/v1/services/${enc(app)}/log-keys`);
      return Array.isArray(r) ? r : [];
    },
  });
}

export const useCreateLogIngestKey = (app: string) =>
  useAction((name: string) => post<CreatedLogKey>(`/api/v1/services/${enc(app)}/log-keys`, { name }), [logKeys.ingestKeys(app)]);

/**
 * The token of a stored ingest key (`secret.read`: admins, with an MFA
 * prompt; audited). Never cached: callers hold it briefly and drop it. Keys
 * created before tokens were sealed answer 409 with an explanation.
 */
export const revealLogIngestKey = (id: string) =>
  post<{ id?: string; token?: unknown }>(`/api/v1/log-keys/${enc(id)}/reveal`).then((r) => {
    if (typeof r?.token !== "string" || !r.token) throw new Error("The server returned no token for this key.");
    return r.token;
  });

export const useRevokeLogIngestKey = (app: string) =>
  useAction((id: string) => api<void>("DELETE", `/api/v1/log-keys/${enc(id)}`), [logKeys.ingestKeys(app)]);

/** A signal's stored filter: the same fields as {@link LogFilter}, as the server returns them. */
export interface LogSignalFilter {
  services?: string[];
  instances?: string[];
  nodes?: string[];
  levels?: LogLevel[];
  source?: LogSource;
  container?: string;
  stack?: string;
  q?: string;
}

/** A user's saved log filter ("signal"). Personal: only its owner sees it. */
export interface LogSignal {
  id: string;
  name: string;
  filter: LogSignalFilter;
  created_at: number;
  updated_at: number;
}

/**
 * `now` narrowed by a signal: the searches join with AND, and every other
 * part the signal has replaces that part. Services and single nodes of
 * services are one part, since a search ORs them.
 */
export const narrowed = (now: LogFilter, s: LogSignalFilter): LogFilter => ({
  ...now,
  ...(s.services || s.instances ? { services: undefined, instances: undefined } : {}),
  ...s,
  q: s.q ? addCondition(now.q, s.q) : now.q,
});

/** The parts of a log filter a signal stores, without empty values. */
export function signalFilter(f: LogFilter): LogSignalFilter {
  const list = (v?: string[]) => (v?.length ? [...v].sort() : undefined);
  const text = (v?: string) => v?.trim() || undefined;
  return {
    services: list(f.services),
    instances: list(f.instances),
    nodes: list(f.nodes),
    levels: f.levels?.length ? [...f.levels].sort() : undefined,
    source: f.source,
    container: text(f.container),
    stack: text(f.stack),
    q: text(f.q),
  };
}

/** Whether a filter is what a signal stores (order and empty values ignored). */
export function isSignal(f: LogFilter, s: LogSignal): boolean {
  return JSON.stringify(signalFilter(f)) === JSON.stringify(signalFilter(s.filter));
}

/** Whether a filter selects anything, so it can be saved as a signal. */
export const hasFilter = (f: LogFilter) => Object.values(signalFilter(f)).some((v) => v !== undefined);

export function useLogSignals() {
  return useQuery({
    queryKey: logKeys.signals(),
    queryFn: async () => {
      const r = await get<{ items?: LogSignal[] }>("/api/v1/me/log-signals");
      return Array.isArray(r?.items) ? r.items : [];
    },
  });
}

export const useSaveLogSignal = () =>
  useAction((b: { name: string; filter: LogSignalFilter }) => post<LogSignal>("/api/v1/me/log-signals", b), [logKeys.signals()]);

export const useUpdateLogSignal = () =>
  useAction((b: { id: string; name: string; filter: LogSignalFilter }) => api<LogSignal>("PUT", `/api/v1/me/log-signals/${enc(b.id)}`, { name: b.name, filter: b.filter }), [logKeys.signals()]);

export const useDeleteLogSignal = () => useAction((id: string) => api<void>("DELETE", `/api/v1/me/log-signals/${enc(id)}`), [logKeys.signals()]);

/** Parses the `levels` URL value; unknown names are dropped. */
export const parseLevels = (v: unknown): LogLevel[] | undefined => {
  if (typeof v !== "string" || !v) return undefined;
  const out = v.split(",").filter(isLevel);
  return out.length ? out : undefined;
};

/** Parses a comma list from the URL (`services`, `nodes`); empty items are dropped. */
export const parseList = (v: unknown): string[] | undefined => {
  if (typeof v !== "string" || !v) return undefined;
  const out = [...new Set(v.split(",").map((x) => x.trim()).filter(Boolean))];
  return out.length ? out : undefined;
};
