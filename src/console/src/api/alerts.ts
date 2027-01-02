import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, api, get, post } from "./client";
import { keys } from "./keys";
import type { PrincipalValue } from "./principals";
import { type SilenceMark, normMark } from "./silences";

/** Alerts (#11, D-087). */
export type Severity = "info" | "warning" | "major" | "critical";
export type AlarmState = "firing" | "resolved" | "ended";

export type Condition =
  | { kind: "threshold"; cmp: "gt" | "ge" | "lt" | "le" | "eq" | "ne"; value: number }
  | { kind: "state_in"; states: string[] }
  | { kind: "state_not_in"; states: string[] };

export type Mode =
  | { mode: "immediate" }
  | { mode: "sustained"; for_ms: number }
  | { mode: "window_average"; window_ms: number; min_coverage_pct: number }
  | { mode: "repeated"; count: number; window_ms: number; min_spacing_ms: number }
  | { mode: "any_in_window"; window_ms: number };

export interface RuleSpec {
  trigger: Condition;
  mode: Mode;
  recovery: { condition?: Condition | null; hold_ms: number };
}

export const TERMINAL_OPEN = "terminal.open";
export const TERMINAL_COMMAND = "terminal.command";
/** Somebody waits for an approval (D-336). */
export const APPROVAL_NEEDED = "terminal.request";
/** Somebody used break-glass (D-336). */
export const BREAK_GLASS_USED = "terminal.break_glass";
/** A shell that should be recorded is not (D-337). */
export const SESSION_UNRECORDED = "terminal.unrecorded";
/** Whether a rule about `subject` has no condition, only nodes: Forge itself says when it fires. */
export const isAskedSubject = (subject: string) => subject === APPROVAL_NEEDED || subject === BREAK_GLASS_USED || subject === SESSION_UNRECORDED;
/** Whether a rule about `subject` has a `TerminalSpec` as its condition (D-325). */
export const isTerminalSubject = (subject: string) => subject === TERMINAL_OPEN || subject === TERMINAL_COMMAND || isAskedSubject(subject);

export type TerminalField = "command" | "account" | "person" | "login" | "node" | "environment" | "service" | "container" | "kind";

export interface TerminalCondition {
  field: TerminalField;
  op: "matches" | "not_matches";
  /** A regular expression in Rust's syntax. */
  pattern: string;
}

/** The condition of a rule about terminals; every condition must hold. */
export interface TerminalSpec {
  conditions: TerminalCondition[];
  /** Also look at commands that other commands started. */
  include_started: boolean;
  /** Put the command into the alarm and its messages. */
  show_command: boolean;
  /** Minutes without a match until a command alarm resolves. */
  quiet_minutes: number;
}

/** What a rule watches: nodes, services, package installations (databases included) or ingress certificates, uploaded and from Let's Encrypt (D-118). No ids: every one of that kind. */
export type RuleScopeKind = "servers" | "services" | "installations" | "certificates";
export type RuleScope = { kind: RuleScopeKind; ids?: string[] };

export interface AlertRule {
  id: string;
  workspace_id: string;
  name: string;
  description: string;
  enabled: boolean;
  severity: Severity;
  scope: RuleScope;
  subject: string;
  /** A `TerminalSpec` for the subjects of `isTerminalSubject`, else a `RuleSpec`. */
  spec: RuleSpec | TerminalSpec;
  revision: number;
  created_at: number;
  updated_at: number;
  /** Plain description of the condition (`GET /alert-rules/{id}` only). */
  condition?: string | null;
  /** How much of its scope the rule sees now: of one rule and of a saved one; `null` for rules about terminals. */
  coverage?: RuleCoverage | null;
}

/** A resource of a rule's scope without current data, one per node it is missing on. */
export interface MissingResource {
  resource: { kind: string; id: string };
  name: string;
  server_id?: string;
  reason: "no_data" | "stale" | "deleted";
  last_at?: number;
}

export interface RuleCoverage {
  total: number;
  reporting: number;
  missing: MissingResource[];
  /** In one sentence, when something is missing. */
  warning?: string;
}

export interface Alarm {
  id: string;
  rule_id: string;
  rule_revision: number;
  title: string;
  severity: Severity;
  resource: { kind: string; id: string };
  server?: string;
  subject: string;
  state: AlarmState;
  fired_value: { type: "num" | "state"; value: number | string } | null;
  fired_at: number;
  resolved_at?: number;
  end_reason?: string;
  acknowledged_by?: string;
  acknowledged_at?: number;
  previous?: string;
  /** Present while the alarm fires and an active silence holds its notifications back. */
  silence?: SilenceMark;
  /** Present while it still fires although the problem is over: the rule's recovery time runs (older servers send none). */
  recovering?: { since: number; until: number };
}

/** Keeps the alarm as the server sent it, with a usable `silence` or none (older servers send none). */
const withMark = <T extends Alarm>(a: T): T => ({ ...a, silence: normMark((a as { silence?: unknown }).silence) });

export interface AlarmEvent {
  at: number;
  kind: string;
  /** Who did it; the server sends `{ type, id }`. Shown with `PrincipalName`. */
  actor?: PrincipalValue;
  detail: { note?: string; reason?: string; value?: unknown; /** The terminal of a terminal rule's alarm. */ session?: string };
}

export type RuleInput = Omit<AlertRule, "id" | "workspace_id" | "revision" | "created_at" | "updated_at" | "condition" | "coverage">;

export const useAlarms = (active: boolean, enabled = true) =>
  useQuery({
    queryKey: keys.alarms(active),
    enabled,
    queryFn: () => get<Alarm[]>(`/api/v1/alarms?limit=200${active ? "&active=true" : ""}`).then((l) => (Array.isArray(l) ? l.map(withMark) : [])),
    refetchInterval: 15_000,
  });

export const useAlarm = (id: string | null) =>
  useQuery({
    queryKey: keys.alarm(id),
    queryFn: () => get<Alarm & { events: AlarmEvent[] }>(`/api/v1/alarms/${id}`).then(withMark),
    enabled: !!id,
  });

export const useAlertRules = () => useQuery({ queryKey: keys.alertRules, queryFn: () => get<AlertRule[]>(`/api/v1/alert-rules`) });

/** One rule with its coverage, counted again while it is shown. */
export const useAlertRule = (id: string) =>
  useQuery({ queryKey: keys.alertRule(id), queryFn: () => get<AlertRule>(`/api/v1/alert-rules/${id}`), refetchInterval: 30_000 });

function useInvalidating<A, R>(fn: (a: A) => Promise<R>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: async () => {
      await Promise.all([keys.alarmsAll, keys.alarmAll, keys.alertRules].map((k) => qc.invalidateQueries({ queryKey: k })));
    },
  });
}

export const useSaveRule = () =>
  useInvalidating((b: { id?: string; rule: RuleInput }) =>
    b.id ? api<AlertRule>("PUT", `/api/v1/alert-rules/${b.id}`, b.rule) : post<AlertRule>(`/api/v1/alert-rules`, b.rule),
  );
export const useDeleteRule = () => useInvalidating((id: string) => api<void>("DELETE", `/api/v1/alert-rules/${id}`));
export const useAcknowledge = () =>
  useInvalidating((b: { id: string; note: string; undo?: boolean }) =>
    b.undo ? post<Alarm>(`/api/v1/alarms/${b.id}/unacknowledge`, {}) : post<Alarm>(`/api/v1/alarms/${b.id}/acknowledge`, { note: b.note }),
  );
export const useAddNote = () => useInvalidating((b: { id: string; note: string }) => post<void>(`/api/v1/alarms/${b.id}/notes`, { note: b.note }));

// ------------------------------------------------------------- catalogue (D-118)

/** Query keys of the alert catalogue. */
export const alertKeys = {
  subjects: () => ["alert-subjects"] as const,
  templates: (place?: Place) => ["alert-rule-templates", place ?? "all"] as const,
  /** Under `alarms`, so whatever refreshes alarms refreshes the stats. */
  stats: (spanMs: number) => [...keys.alarmsAll, "stats", spanMs] as const,
};

/** One subject a rule can watch (`GET /api/v1/alert-subjects`). */
export interface SubjectInfo {
  /** The subject, or a pattern like `health.readiness.{check}`. */
  subject: string;
  pattern: boolean;
  /** `event`: something that happens; the condition is a `TerminalSpec`. */
  kind: "number" | "state" | "event";
  states?: string[];
  /** `percent`, `ratio`, `seconds` or `days`. */
  unit?: string;
  scopes: RuleScopeKind[];
  source: "agent" | "probe" | "control_plane";
  description: string;
}

export interface SubjectList {
  subjects: SubjectInfo[];
  /** Concrete `health.*` subjects observed on the workspace's services. */
  seen_health: string[];
}

export type Place = "node" | "service" | "database" | "certificate" | "any";

/** A ready-made rule (`GET /api/v1/alert-rule-templates`). */
export interface AlertTemplate {
  id: string;
  place: Place;
  name: string;
  description: string;
  severity: Severity;
  /** May contain `{check}`: a health check name fills it. */
  subject: string;
  scope: RuleScopeKind;
  spec: RuleSpec | TerminalSpec;
}

export const useAlertSubjects = () =>
  useQuery({ queryKey: alertKeys.subjects(), queryFn: () => get<SubjectList>(`/api/v1/alert-subjects`), staleTime: 60_000 });

export const useAlertTemplates = (place?: Place) =>
  useQuery({
    queryKey: alertKeys.templates(place),
    queryFn: () => get<AlertTemplate[]>(`/api/v1/alert-rule-templates${place ? `?place=${place}` : ""}`),
    staleTime: 5 * 60_000,
  });

/** The catalogue entry of a concrete subject (`health.liveness.http` matches its pattern). */
export function subjectInfo(list: SubjectInfo[] | undefined, subject: string): SubjectInfo | undefined {
  const all = list ?? [];
  return (
    all.find((s) => s.subject === subject) ??
    all.find((s) => s.pattern && subject.startsWith(s.subject.replace("{check}", "")) && subject.length > s.subject.length - "{check}".length)
  );
}

const SUBJECT_NAMES: Record<string, string> = {
  "node.agent.status": "Agent connection",
  "node.cert.expires_in_days": "Agent certificate expiry",
  "node.cpu.percent": "CPU usage",
  "node.mem.used_percent": "Memory usage",
  "node.disk.used_percent": "Root disk usage",
  "node.disk.max_used_percent": "Fullest disk usage",
  "node.swap.used_percent": "Swap usage",
  "node.load.per_cpu": "Load per CPU",
  "node.uptime.seconds": "Uptime",
  "package.state": "Package service state",
  "package.status": "Package status",
  "app.instance.state": "Instance state",
  "app.deploy.status": "Deployment status",
  "app.tag_watch.failures": "Failed image tag checks",
  "tls.cert.expires_in_days": "TLS certificate expiry",
  "tls.cert.state": "TLS certificate state",
  [TERMINAL_OPEN]: "Terminal opened",
  [TERMINAL_COMMAND]: "Command run in a terminal",
  [APPROVAL_NEEDED]: "Approval needed",
  [BREAK_GLASS_USED]: "Break-glass used",
  [SESSION_UNRECORDED]: "Session not recorded",
};

/** A plain name for a rule subject; one without a name keeps its id. */
export function subjectName(subject: string): string {
  const [area, purpose, check] = subject.split(".");
  if (area === "health" && purpose && check) return `${purpose[0]!.toUpperCase()}${purpose.slice(1)} check: ${check}`;
  return SUBJECT_NAMES[subject] ?? subject;
}

// ------------------------------------------------------------- stats

/** `GET /api/v1/alarms/stats`, normalized; `available` is false when the server predates it. */
interface AlarmStats {
  available: boolean;
  per_day: { t: number; fired: number; resolved: number }[];
  per_rule: { rule_id: string; rule_name: string; fired: number }[];
  /** Mean time to resolve over the window, or null with nothing resolved. */
  mttr_ms: number | null;
  deliveries: { sent: number; failed: number; pending: number };
}

const statNum = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);

/** Alarm counts per day and per rule, time to resolve and delivery outcomes since `spanMs` ago. */
export const useAlarmStats = (spanMs: number) =>
  useQuery({
    queryKey: alertKeys.stats(spanMs),
    queryFn: async (): Promise<AlarmStats> => {
      try {
        const r = await get<Partial<Record<keyof AlarmStats, unknown>>>(`/api/v1/alarms/stats?since=${Date.now() - spanMs}`);
        const list = <T,>(v: unknown): Partial<T>[] => (Array.isArray(v) ? v.filter((x) => x && typeof x === "object") : []);
        const d = (r?.deliveries && typeof r.deliveries === "object" ? r.deliveries : {}) as Record<string, unknown>;
        return {
          available: true,
          per_day: list<AlarmStats["per_day"][number]>(r?.per_day)
            .map((x) => ({ t: statNum(x.t), fired: statNum(x.fired), resolved: statNum(x.resolved) }))
            .sort((a, b) => a.t - b.t),
          per_rule: list<AlarmStats["per_rule"][number]>(r?.per_rule).map((x) => ({
            rule_id: typeof x.rule_id === "string" ? x.rule_id : "",
            rule_name: typeof x.rule_name === "string" && x.rule_name ? x.rule_name : "Rule",
            fired: statNum(x.fired),
          })),
          mttr_ms: typeof r?.mttr_ms === "number" && Number.isFinite(r.mttr_ms) ? r.mttr_ms : null,
          deliveries: { sent: statNum(d.sent), failed: statNum(d.failed), pending: statNum(d.pending) },
        };
      } catch (e) {
        if (e instanceof ApiError && e.status === 404) return { available: false, per_day: [], per_rule: [], mttr_ms: null, deliveries: { sent: 0, failed: 0, pending: 0 } };
        throw e;
      }
    },
    retry: (n, e) => !(e instanceof ApiError && e.status < 500) && n < 2,
    refetchInterval: 60_000,
    staleTime: 30_000,
  });
