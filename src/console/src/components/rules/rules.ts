// The pure parts of command rules (D-336): the editor's form and its request
// body, a rule in words, and what a tried command comes to.
import { DAYS } from "../../api/accessWindows";
import type { ApprovalTimes, CommandRule, NewRule, RuleMatch, RuleResult, RuleTest, RuleVerdict } from "../../api/remoteRules";
import { browserZone } from "../../lib/zones";
import { type HoursForm, hoursProblem } from "../access/windows";
import type { FTone } from "../ui/forge";

/** The server's limits (`forge-core/src/remote_rules.rs`). */
const LONGEST_NAME = 80;
const MOST_LISTED = 50;
const LONGEST_PATTERN = 500;
const LONGEST_COMMAND = 4_000;
export const MOST_APPROVERS = 3;

// ------------------------------------------------------------------ in words

export const RESULT: Record<RuleResult, { label: string; tone: FTone; help: string }> = {
  allow: { label: "Allow", tone: "ok", help: "It starts. A stricter rule that matches too still counts." },
  reason: { label: "Ask for a reason", tone: "acc", help: "It starts once the person gave a reason, which is kept in the audit log." },
  approve: { label: "Ask for approval", tone: "warn", help: "It waits until somebody else approves it." },
  block: { label: "Block", tone: "bad", help: "It does not start. Break-glass does not go past it." },
};

export const MATCH_KINDS = [
  { id: "program", label: "Programs by name", help: "Also behind sudo, env, nohup and the like, and in every part of a pipe or a list." },
  { id: "exact", label: "One exact command line", help: "This line and no other. The only way to allow a command Forge does not understand." },
  { id: "unknown", label: "Commands no other rule names", help: "Also what Forge cannot be sure of, such as sh -c, eval, $(…) or a script by its path." },
  { id: "shell", label: "A shell on a node", help: "A terminal. What is typed in it later is not checked." },
  { id: "container", label: "Anything in a container", help: "A shell or a command in a container." },
  { id: "any", label: "Every command and shell", help: "Everything, on nodes and in containers." },
] as const;
export type MatchKind = (typeof MATCH_KINDS)[number]["id"];

/** What a rule matches, without the names: those are shown beside it. */
export function matchText(m: RuleMatch | null): string {
  switch (m?.kind) {
    case "any":
      return "Every command and shell";
    case "unknown":
      return "Commands no other rule names";
    case "shell":
      return "A shell on a node";
    case "container":
      return "A shell or command in a container";
    case "program":
      return m.names.join(", ") || "No program";
    case "exact":
      return m.command || "—";
    default:
      return "Not known to this console";
  }
}

/** `Every account`, `Root and its equals`, or the names. */
export const accountsText = (r: Pick<CommandRule, "accounts" | "privileged_accounts">): string => (r.privileged_accounts ? "Root and its equals" : r.accounts.length ? r.accounts.join(", ") : "Every account");

/** Whether this console knows all of the rule; saving any other would lose a part of it. */
export const isKnown = (r: CommandRule): boolean => r.matches !== null && r.result !== null;

// ------------------------------------------------------------------ the form

export interface RuleForm {
  name: string;
  enabled: boolean;
  result: RuleResult;
  match: MatchKind;
  programs: string[];
  /** A regular expression, or empty. */
  pattern: string;
  command: string;
  /** `kind:id`; empty until the workspace is known. */
  scope: string;
  protectedOnly: boolean;
  /** `user:id` and `group:id`; empty: everybody. */
  who: string[];
  about: "any" | "privileged" | "named";
  accounts: string[];
  timed: boolean;
  hours: HoursForm;
  approvers: number;
  /** A group id, or empty: anybody who may approve. */
  approverGroup: string;
  /** Keep the output of a command it matches. */
  keepOutput: boolean;
}

export const emptyRuleForm = (scope = ""): RuleForm => ({
  name: "",
  enabled: true,
  result: "approve",
  match: "program",
  programs: [],
  pattern: "",
  command: "",
  scope,
  protectedOnly: false,
  who: [],
  about: "any",
  accounts: [],
  timed: false,
  hours: { start: "18:00", end: "08:00", zone: browserZone() || "UTC", days: [...DAYS] },
  approvers: 1,
  approverGroup: "",
  keepOutput: false,
});

/** The form of a rule that is there. */
export function formOf(r: CommandRule): RuleForm {
  const m = r.matches;
  const form = emptyRuleForm(`${r.scope.kind}:${r.scope.id}`);
  return {
    ...form,
    name: r.name,
    enabled: r.enabled,
    result: r.result ?? form.result,
    match: m?.kind ?? form.match,
    programs: m?.kind === "program" ? m.names : [],
    pattern: m?.kind === "program" ? (m.arguments ?? "") : "",
    command: m?.kind === "exact" ? m.command : "",
    protectedOnly: r.protected_only,
    who: r.who.map((w) => `${w.kind}:${w.id}`),
    about: r.privileged_accounts ? "privileged" : r.accounts.length ? "named" : "any",
    accounts: r.accounts,
    timed: !!r.hours,
    hours: r.hours ?? form.hours,
    approvers: Math.min(Math.max(r.approvers, 1), MOST_APPROVERS),
    approverGroup: r.approver_group?.id ?? "",
    keepOutput: r.keep_output,
  };
}

const bytesOf = (s: string) => new TextEncoder().encode(s).length;

/** Splits what somebody typed or pasted into program names. */
export const splitPrograms = (text: string): string[] => text.split(/[\s,]+/).filter(Boolean);

/** What is wrong with a program name, or `null`. */
export function programProblem(name: string): string | null {
  if (name.includes("/")) return `"${name}": name the program without its folder`;
  return /^[!-~]{1,64}$/.test(name) ? null : `"${name}" is not a program name: at most 64 plain characters`;
}

/** The first thing that keeps the rule from being saved, or `null`. */
export function ruleProblem(f: RuleForm): string | null {
  const name = f.name.trim();
  if (!name) return "Name the rule";
  if ([...name].length > LONGEST_NAME) return `The name is longer than ${LONGEST_NAME} characters`;
  if (f.match === "program") {
    if (!f.programs.length) return "Name a program";
    if (f.programs.length > MOST_LISTED) return `At most ${MOST_LISTED} programs`;
    if (bytesOf(f.pattern) > LONGEST_PATTERN) return "The pattern for arguments is too long";
  }
  if (f.match === "exact" && !f.command.trim()) return "Enter the command line";
  if (f.match === "exact" && bytesOf(f.command) > LONGEST_COMMAND) return "The command line is too long";
  if (f.match === "unknown" && f.result === "allow") return "A rule cannot allow what Forge does not understand. Without a rule it is allowed";
  if (!f.scope) return "Choose where it holds";
  if (f.who.length > MOST_LISTED) return `At most ${MOST_LISTED} people and groups`;
  if (f.about === "named" && !f.accounts.length) return "Name an account";
  if (f.about === "named" && f.accounts.length > MOST_LISTED) return `At most ${MOST_LISTED} accounts`;
  return f.timed ? hoursProblem(f.hours) : null;
}

function matchOf(f: RuleForm): RuleMatch {
  if (f.match === "program") return { kind: "program", names: f.programs, ...(f.pattern ? { arguments: f.pattern } : {}) };
  if (f.match === "exact") return { kind: "exact", command: f.command };
  return { kind: f.match };
}

const idsOf = (who: readonly string[], kind: string) => who.flatMap((w) => (w.startsWith(`${kind}:`) ? [w.slice(kind.length + 1)] : []));

/** The request for a form without a problem. */
export function ruleBody(f: RuleForm): NewRule {
  return {
    name: f.name.trim(),
    enabled: f.enabled,
    scope: f.scope,
    protected_only: f.protectedOnly,
    users: idsOf(f.who, "user"),
    groups: idsOf(f.who, "group"),
    accounts: f.about === "named" ? f.accounts : [],
    privileged_accounts: f.about === "privileged",
    ...(f.timed ? { hours: { ...f.hours, days: DAYS.filter((d) => f.hours.days.includes(d)) } } : {}),
    matches: matchOf(f),
    result: f.result,
    ...(f.result === "approve" ? { approvers: f.approvers, ...(f.approverGroup ? { approver_group: f.approverGroup } : {}) } : {}),
    ...(f.keepOutput ? { keep_output: true } : {}),
  };
}

// ------------------------------------------------------------------ trying a command

export interface TryForm {
  server: string;
  account: string;
  /** A user id; empty: yourself. */
  user: string;
  what: "command" | "shell";
  command: string;
  container: boolean;
  allRules: boolean;
}

/** What keeps it from being tried, or `null`. */
export function tryProblem(f: TryForm): string | null {
  if (!f.server) return "Choose a node";
  if (!f.container && !f.account.trim()) return "Name the account";
  return f.what === "command" && !f.command.trim() ? "Enter a command" : null;
}

export const tryBody = (f: TryForm): RuleTest => ({
  server_id: f.server,
  // In a container there is no account of the node.
  account: f.container ? "" : f.account.trim(),
  ...(f.user ? { user: f.user } : {}),
  ...(f.what === "command" ? { command: f.command } : { shell: true }),
  ...(f.container ? { container: true } : {}),
  ...(f.allRules ? { all_rules: true } : {}),
});

/** What would happen, in a sentence. */
export function verdictText(v: RuleVerdict): string {
  const reason = v.reason_required ? " A reason is needed too." : "";
  switch (v.result) {
    case "allow":
      return v.matched.length ? "It would start at once." : "No rule matches, so it would start at once.";
    case "reason":
      return "It would start once a reason is given.";
    case "approve":
      return `It would wait for ${v.approvers > 1 ? `${v.approvers} other people` : "somebody else"} to approve it.${reason}`;
    case "block":
      return "It would not start.";
    default:
      return "This console does not know the result. Reload the page after an update.";
  }
}

// ------------------------------------------------------------------ times

/** What is wrong with the times, as typed, or the times. */
export function timesOf(answer: string, use: string): ApprovalTimes | string {
  const whole = (s: string, most: number) => (/^\d+$/.test(s.trim()) && Number(s) >= 1 && Number(s) <= most ? Number(s) : null);
  const answer_minutes = whole(answer, 1_440);
  const use_minutes = whole(use, 240);
  if (answer_minutes === null) return "Minutes to answer: 1 to 1440";
  if (use_minutes === null) return "Minutes to use it: 1 to 240";
  return { answer_minutes, use_minutes };
}
