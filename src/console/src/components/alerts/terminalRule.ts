// The condition of an alert rule about terminals (D-325), as the dialog edits
// it: form values from a spec, the spec from form values, and both in words.
import { APPROVAL_NEEDED, SESSION_UNRECORDED, TERMINAL_OPEN, type TerminalCondition, type TerminalField, type TerminalSpec, isAskedSubject, isTerminalSubject } from "../../api/alerts";

/** The server's limits (`forge-alerts/src/terminal/rule.rs`). */
export const MAX_CONDITIONS = 20;
const MAX_PATTERN = 500;
const MAX_QUIET = 1440;
const DEFAULT_QUIET = 15;
const QUIET_WRONG = `The quiet time is a whole number of minutes from 1 to ${MAX_QUIET}.`;

export const FIELDS: { id: TerminalField; label: string; hint: string; example: string }[] = [
  { id: "command", label: "Command", hint: "The command line, with secrets masked", example: "\\brm\\s+-rf\\b" },
  { id: "account", label: "Ran as", hint: "The account the command ran as", example: "^root$" },
  { id: "person", label: "Person", hint: "Who opened the terminal", example: "ann|ben" },
  { id: "login", label: "Login", hint: "The account they signed in to the node as", example: "^root$" },
  { id: "node", label: "Node", hint: "The node's name", example: "^lab-" },
  { id: "environment", label: "Environment", hint: "The container's environment; for a node, any that runs on it", example: "(?i)prod" },
  { id: "service", label: "Service", hint: "The service or stack the container belongs to", example: "^web$" },
  { id: "container", label: "Container", hint: "The container's name", example: "postgres" },
  { id: "kind", label: "Kind", hint: "terminal, container or exec", example: "container|exec" },
];

/** The fields a rule about `subject` can look at: opening a terminal has no command yet. */
export const fieldsFor = (subject: string) => (subject === TERMINAL_OPEN ? FIELDS.filter((f) => f.id !== "command" && f.id !== "account") : FIELDS);

export interface TerminalForm {
  conditions: TerminalCondition[];
  includeStarted: boolean;
  showCommand: boolean;
  /** Minutes, as typed. */
  quiet: string;
}

const isField = (v: unknown): v is TerminalField => FIELDS.some((f) => f.id === v);

/** Form values of a stored spec or a template's. Anything else gives the defaults. */
export function terminalFields(spec: unknown): TerminalForm {
  const s = (spec && typeof spec === "object" ? spec : {}) as Partial<Record<keyof TerminalSpec, unknown>>;
  const rows: unknown[] = Array.isArray(s.conditions) ? s.conditions : [];
  return {
    conditions: rows.flatMap((x) => {
      const c = (x ?? {}) as Partial<Record<keyof TerminalCondition, unknown>>;
      return isField(c.field) ? [{ field: c.field, op: c.op === "not_matches" ? "not_matches" : "matches", pattern: typeof c.pattern === "string" ? c.pattern : "" }] : [];
    }),
    includeStarted: s.include_started === true,
    showCommand: s.show_command === true,
    quiet: String(typeof s.quiet_minutes === "number" ? s.quiet_minutes : DEFAULT_QUIET),
  };
}

/** The rows after the subject changes: ones it cannot look at go, and a command rule starts with a command. */
export function conditionsFor(subject: string, rows: TerminalCondition[]): TerminalCondition[] {
  if (isAskedSubject(subject)) return [];
  const allowed = fieldsFor(subject);
  const kept = rows.filter((r) => allowed.some((f) => f.id === r.field));
  if (subject === TERMINAL_OPEN || kept.some((r) => r.field === "command")) return kept;
  return [{ field: "command", op: "matches", pattern: "" }, ...kept];
}

/** The spec to save, or why it can't be saved. The server alone checks the patterns' syntax. */
export function toTerminalSpec(subject: string, f: TerminalForm): TerminalSpec | string {
  const quiet = f.quiet.trim() === "" ? NaN : Number(f.quiet);
  const quietOk = Number.isInteger(quiet) && quiet >= 1 && quiet <= MAX_QUIET;
  // Only the nodes say when such a rule fires; of the rest, a session that is not recorded has the quiet time.
  if (isAskedSubject(subject)) {
    if (subject === SESSION_UNRECORDED && !quietOk) return QUIET_WRONG;
    return { conditions: [], include_started: false, show_command: false, quiet_minutes: subject === SESSION_UNRECORDED ? quiet : DEFAULT_QUIET };
  }
  if (f.conditions.length > MAX_CONDITIONS) return `A rule has at most ${MAX_CONDITIONS} conditions.`;
  if (f.conditions.some((c) => !c.pattern)) return "Fill in the pattern of every condition, or remove the row.";
  if (f.conditions.some((c) => [...c.pattern].length > MAX_PATTERN)) return `A pattern has at most ${MAX_PATTERN} characters.`;
  if (subject === TERMINAL_OPEN) {
    if (f.conditions.some((c) => c.field === "command" || c.field === "account")) return "A rule about opening a terminal cannot look at commands.";
  } else if (!f.conditions.some((c) => c.field === "command")) return "Add a condition on the command.";
  if (!quietOk) return QUIET_WRONG;
  return { conditions: f.conditions, include_started: f.includeStarted, show_command: f.showCommand, quiet_minutes: quiet };
}

const fieldName = (id: TerminalField) => (FIELDS.find((f) => f.id === id)?.label ?? id).toLowerCase();

/** `command matches rm and login does not match ^root$`; empty without conditions. */
const conditionsText = (rows: TerminalCondition[]) => rows.map((c) => `${fieldName(c.field)} ${c.op === "matches" ? "matches" : "does not match"} ${c.pattern || "…"}`).join(" and ");

/** A saved terminal rule's condition for the rules list; undefined for a measured rule. */
export function terminalRuleText(rule: { subject: string; spec: unknown }): string | undefined {
  if (!isTerminalSubject(rule.subject)) return undefined;
  if (rule.subject === SESSION_UNRECORDED) return "A shell that should be recorded is not";
  if (isAskedSubject(rule.subject)) return rule.subject === APPROVAL_NEEDED ? "Until somebody decides" : "Until somebody reviews it";
  const text = conditionsText(terminalFields(rule.spec).conditions);
  return text ? `When ${text}` : "Any terminal";
}

/** The dialog's sentence; `who` is the watched nodes, such as "any node". */
export function terminalSummary(subject: string, f: TerminalForm, who: string): string {
  const quiet = `${f.quiet.trim() || "…"} ${f.quiet.trim() === "1" ? "minute" : "minutes"}`;
  if (subject === SESSION_UNRECORDED) return `Fires when a shell on ${who} should be recorded and is not; resolves after ${quiet}.`;
  if (isAskedSubject(subject))
    return subject === APPROVAL_NEEDED
      ? `Fires when somebody asks for an approval on ${who}; resolves when it is decided, taken back or runs out.`
      : `Fires when somebody uses break-glass on ${who}; resolves when somebody else reviews it.`;
  const text = conditionsText(f.conditions);
  const where = text ? ` where ${text}` : "";
  return subject === TERMINAL_OPEN
    ? `Fires when somebody opens a terminal on ${who}${where}; resolves when the terminal ends.`
    : `Fires when a command runs in a terminal on ${who}${where}; resolves after ${quiet} without another match.`;
}

/** A forge value (`{ type, value }`) as text; undefined when there is none. */
export function valueText(v: unknown): string | undefined {
  const x = v && typeof v === "object" ? (v as { value?: unknown }).value : v;
  return typeof x === "string" || typeof x === "number" ? String(x) : undefined;
}
