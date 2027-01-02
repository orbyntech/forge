// Command rules (D-336): what is allowed, asked about or blocked before a
// command or a shell starts on a node (`/api/v1/remote-access/rules`). Every
// reader normalizes, so a field the server leaves out never breaks a page.
import { type QueryKey, useQuery } from "@tanstack/react-query";

import { DAYS, type Day } from "./accessWindows";
import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import { type Named, toNamed } from "./loginGrants";

const enc = encodeURIComponent;
const BASE = "/api/v1/remote-access";

// ------------------------------------------------------------------ types

/** The least strict first; the strictest rule that matches counts. */
export const RULE_RESULTS = ["allow", "reason", "approve", "block"] as const;
export type RuleResult = (typeof RULE_RESULTS)[number];

/** What a rule matches. */
export type RuleMatch =
  | { kind: "any" | "unknown" | "shell" | "container" }
  /** `arguments`: a regular expression. */
  | { kind: "program"; names: string[]; arguments?: string }
  | { kind: "exact"; command: string };

interface RuleHours {
  days: Day[];
  /** `HH:MM`. */
  start: string;
  /** `HH:MM`; at or before `start`: on the next day. */
  end: string;
  /** An IANA time zone. */
  zone: string;
}

export interface CommandRule {
  id: string;
  name: string;
  enabled: boolean;
  scope: Named;
  /** Only on nodes of protected environments. */
  protected_only: boolean;
  /** Empty: everybody. */
  who: Named[];
  /** Empty: every account, or the privileged ones. */
  accounts: string[];
  /** Only `root` and accounts that are root in practice. */
  privileged_accounts: boolean;
  hours: RuleHours | null;
  /** `null` when the server sent a kind this console does not know. */
  matches: RuleMatch | null;
  /** `null` when the server sent a result this console does not know. */
  result: RuleResult | null;
  approvers: number;
  approver_group: Named | null;
  /** The output of a command it matches is kept (D-337). */
  keep_output: boolean;
  created_by: string;
  updated_at: number | null;
}

/** Body of `POST /rules` and `PUT /rules/{id}`: always the whole rule. */
export interface NewRule {
  name: string;
  enabled: boolean;
  /** `kind:id`. */
  scope: string;
  protected_only: boolean;
  users: string[];
  groups: string[];
  accounts: string[];
  privileged_accounts: boolean;
  hours?: RuleHours;
  matches: RuleMatch;
  result: RuleResult;
  /** With `approve` only. */
  approvers?: number;
  /** With `approve` only: a group id. */
  approver_group?: string;
  /** Left out means no. */
  keep_output?: true;
}

/** Body of `POST /rules/test`: one of `command` and `shell`. */
export interface RuleTest {
  server_id: string;
  account: string;
  /** Default: yourself. */
  user?: string;
  command?: string;
  shell?: boolean;
  container?: boolean;
  /** As if every rule was switched on. */
  all_rules?: boolean;
}

/** What the rules say about one command or shell. */
export interface RuleVerdict {
  result: RuleResult | null;
  /** The strictest first. */
  matched: { id: string; name: string; result: RuleResult | null }[];
  approvers: number;
  reason_required: boolean;
  /** Why the command is not understood. */
  unknown: string;
  /** The programs found in it. */
  programs: string[];
}

export interface ApprovalTimes {
  /** Minutes until a request nobody answered ends. */
  answer_minutes: number;
  /** Minutes in which an approved request must be used. */
  use_minutes: number;
}

// ------------------------------------------------------------------ normalizers

type Obj = Record<string, unknown>;
const obj = (x: unknown): Obj => (x && typeof x === "object" && !Array.isArray(x) ? (x as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const strs = (v: unknown): string[] => arr(v).filter((x): x is string => typeof x === "string" && x !== "");
const toResult = (v: unknown): RuleResult | null => RULE_RESULTS.find((r) => r === v) ?? null;

function toMatch(v: unknown): RuleMatch | null {
  const m = obj(v);
  switch (m.kind) {
    case "any":
    case "unknown":
    case "shell":
    case "container":
      return { kind: m.kind };
    case "program":
      return { kind: "program", names: strs(m.names), ...(str(m.arguments) ? { arguments: str(m.arguments) } : {}) };
    case "exact":
      return { kind: "exact", command: str(m.command) };
    default:
      return null;
  }
}

function toHours(v: unknown): RuleHours | null {
  if (!v || typeof v !== "object") return null;
  const h = obj(v);
  return { days: DAYS.filter((d) => arr(h.days).includes(d)), start: str(h.start), end: str(h.end), zone: str(h.zone) };
}

/** `GET /rules` normalized: rows without an id are dropped. */
export function normRules(raw: unknown): CommandRule[] {
  return arr(raw).flatMap((x) => {
    const o = obj(x);
    const id = str(o.id);
    if (!id) return [];
    return [
      {
        id,
        name: str(o.name) || "—",
        enabled: o.enabled === true,
        scope: toNamed(o.scope),
        protected_only: o.protected_only === true,
        who: arr(o.who).map(toNamed),
        accounts: strs(o.accounts),
        privileged_accounts: o.privileged_accounts === true,
        hours: toHours(o.hours),
        matches: toMatch(o.matches),
        result: toResult(o.result),
        approvers: num(o.approvers) ?? 0,
        approver_group: o.approver_group ? toNamed(o.approver_group) : null,
        keep_output: o.keep_output === true,
        created_by: str(o.created_by),
        updated_at: num(o.updated_at),
      },
    ];
  });
}

/** `POST /rules/test` normalized. */
export function normVerdict(raw: unknown): RuleVerdict {
  const o = obj(raw);
  return {
    result: toResult(o.result),
    matched: arr(o.matched).map((x) => {
      const m = obj(x);
      return { id: str(m.id), name: str(m.name) || "—", result: toResult(m.result) };
    }),
    approvers: num(o.approvers) ?? 0,
    reason_required: o.reason_required === true,
    unknown: str(o.unknown),
    programs: strs(o.programs),
  };
}

// ------------------------------------------------------------------ queries

const ruleKeys = {
  all: ["command-rules"] as const,
  list: ["command-rules", "list"] as const,
  times: ["command-rules", "times"] as const,
};

const AFTER_CHANGE: QueryKey[] = [ruleKeys.all];

/** An older server has no rules. */
const missing = (e: unknown) => e instanceof ApiError && (e.status === 404 || e.status === 405);

/** The rules at scopes the caller manages; `available` is false on a server without them, other errors surface. */
export const useRules = () =>
  useQuery({
    queryKey: ruleKeys.list,
    staleTime: 15_000,
    retry: false,
    queryFn: (): Promise<{ available: boolean; items: CommandRule[] }> =>
      get<unknown>(`${BASE}/rules`).then(
        (r) => ({ available: true, items: normRules(r) }),
        (e: unknown) => {
          if (missing(e)) return { available: false, items: [] };
          throw e;
        },
      ),
  });

/** How long requests wait; `null` when the server did not say. */
export const useApprovalTimes = () =>
  useQuery({
    queryKey: ruleKeys.times,
    staleTime: 60_000,
    retry: false,
    queryFn: async (): Promise<ApprovalTimes | null> => {
      const o = obj(await get<unknown>(`${BASE}/approval-times`));
      const answer_minutes = num(o.answer_minutes);
      const use_minutes = num(o.use_minutes);
      return answer_minutes !== null && use_minutes !== null ? { answer_minutes, use_minutes } : null;
    },
  });

// ------------------------------------------------------------------ mutations
// All but the test need `remote.rules` on the scope; the client asks for the second factor.

/** Adds a rule, or replaces the one with `id`. */
export const useSaveRule = () =>
  useAction(({ id, rule }: { id?: string; rule: NewRule }) => (id ? api<unknown>("PUT", `${BASE}/rules/${enc(id)}`, rule) : post<unknown>(`${BASE}/rules`, rule)), AFTER_CHANGE);

export const useDeleteRule = () => useAction((id: string) => api<void>("DELETE", `${BASE}/rules/${enc(id)}`), AFTER_CHANGE);

/** Adds the example rules, all switched off. */
export const useAddExampleRules = () => useAction(() => post<unknown>(`${BASE}/rules/examples`).then(normRules), AFTER_CHANGE);

/** What the rules say about a command or shell. Nothing runs, so it invalidates nothing. */
export const useTestRules = () => useAction((b: RuleTest) => post<unknown>(`${BASE}/rules/test`, b).then(normVerdict), []);

export const useSetApprovalTimes = () => useAction((t: ApprovalTimes) => api<unknown>("PUT", `${BASE}/approval-times`, t), AFTER_CHANGE);
