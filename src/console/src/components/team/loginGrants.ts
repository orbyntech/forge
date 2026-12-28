// The pure parts of login grants (D-333): the add form, its request body,
// and findings in plain words. `NodeLoginsTab.tsx` shows them.
import { type LoginFinding, MOST_FINDINGS, type NewLoginGrant } from "../../api/loginGrants";
import { VALID_LOGIN } from "../terminal/accountChoice";

/** Scope kinds a login grant can be for. */
export const GRANT_SCOPES = ["workspace", "cluster", "environment", "server"] as const;

/** The most accounts, and commands, in one grant. */
const MOST_LISTED = 50;
/** The longest command a grant lists, in bytes. */
const LONGEST_COMMAND = 1_000;
/** A year: the longest a grant with an end can last. */
const LONGEST_MINUTES = 525_600;

export const EXPIRIES = [
  { id: "never", label: "Does not expire", minutes: null },
  { id: "8h", label: "8 hours", minutes: 8 * 60 },
  { id: "1d", label: "1 day", minutes: 24 * 60 },
  { id: "30d", label: "30 days", minutes: 30 * 24 * 60 },
  { id: "custom", label: "Until a date…", minutes: null },
] as const;
export type Expiry = (typeof EXPIRIES)[number]["id"];

export interface GrantForm {
  who: "user" | "group";
  /** A user id. */
  user: string;
  /** A group id. */
  group: string;
  /** `kind:id`. */
  scope: string;
  accounts: string[];
  anyAccount: boolean;
  defaultAccount: string;
  /** Only the listed commands, no shell. */
  onlyCommands: boolean;
  /** One command per line. */
  commands: string;
  sshTunnel: boolean;
  expiry: Expiry;
  /** `datetime-local` value for `custom`. */
  until: string;
}

export const emptyGrantForm = (): GrantForm => ({
  who: "user",
  user: "",
  group: "",
  scope: "",
  accounts: [],
  anyAccount: false,
  defaultAccount: "",
  onlyCommands: false,
  commands: "",
  sshTunnel: false,
  expiry: "never",
  until: "",
});

/** The form that would cover a finding. A command that was not listed starts with "only these commands", so that nobody gets a shell by accident. */
export function formForFinding(f: LoginFinding): GrantForm {
  const tunnel = f.reason === "no_ssh_tunnel";
  return {
    ...emptyGrantForm(),
    user: f.user.id,
    scope: f.node.id ? `server:${f.node.id}` : "",
    accounts: !tunnel && f.account ? [f.account] : [],
    onlyCommands: f.reason === "command_not_listed",
    sshTunnel: tunnel,
  };
}

/** Splits what somebody typed or pasted into account names. */
export const splitAccounts = (text: string): string[] => text.split(/[\s,]+/).filter(Boolean);

/** What is wrong with an account name, or `null`. */
export const accountProblem = (name: string): string | null => (VALID_LOGIN.test(name) ? null : `"${name}" is not an account name: letters, digits, ".", "_" and "-", at most 32`);

const commandLines = (text: string): string[] => [...new Set(text.split("\n").map((l) => l.trim()).filter(Boolean))];

/** Minutes from `now` until the grant ends; `null` for never, `NaN` for a date that does not work. */
function minutesOf(form: GrantForm, now: number): number | null {
  if (form.expiry !== "custom") return EXPIRIES.find((e) => e.id === form.expiry)?.minutes ?? null;
  const minutes = Math.ceil((new Date(form.until).getTime() - now) / 60_000);
  return minutes >= 1 && minutes <= LONGEST_MINUTES ? minutes : NaN;
}

/** The first thing that keeps the form from being sent, or `null`. */
export function formProblem(form: GrantForm, now: number): string | null {
  const commands = commandLines(form.commands);
  const def = form.defaultAccount.trim();

  if (form.who === "user" ? !form.user : !form.group) return form.who === "user" ? "Choose a person" : "Choose a group";
  if (!form.scope) return "Choose where it applies";
  if (!form.accounts.length && !form.anyAccount && (!form.sshTunnel || form.onlyCommands)) return "Add an account";
  if (form.accounts.length > MOST_LISTED) return `At most ${MOST_LISTED} accounts`;
  if (def && !VALID_LOGIN.test(def)) return "The default account is not an account name";
  if (def && !form.anyAccount && !form.accounts.includes(def)) return "The default must be one of the accounts";
  if (form.onlyCommands && !commands.length) return "List a command";
  if (form.onlyCommands && commands.length > MOST_LISTED) return `At most ${MOST_LISTED} commands`;
  if (form.onlyCommands && commands.some((c) => new TextEncoder().encode(c).length > LONGEST_COMMAND)) return "A command is too long";
  if (Number.isNaN(minutesOf(form, now))) return form.until ? "The date must be within the next year" : "Choose a date";
  return null;
}

/** The request for a form without a problem. */
export function formBody(form: GrantForm, now: number): NewLoginGrant {
  const def = form.defaultAccount.trim();
  const minutes = minutesOf(form, now);
  return {
    ...(form.who === "user" ? { user: form.user } : { group: form.group }),
    scope: form.scope,
    accounts: form.accounts,
    any_account: form.anyAccount,
    ...(def ? { default_account: def } : {}),
    commands: form.onlyCommands ? commandLines(form.commands) : [],
    // Behind a tunnel every command works, so the server refuses both together.
    ssh_tunnel: form.sshTunnel && !form.onlyCommands,
    ...(minutes ? { expires_in_minutes: minutes } : {}),
  };
}

const REASONS: Record<string, string> = {
  account_not_granted: "No grant names this account",
  privileged_account: "The account has root rights, so a grant must name it",
  account_unknown: "The node does not report it as an ordinary account, so a grant must name it",
  command_not_listed: "The grant lists commands, and this was not one of them",
  no_shell: "The grant allows listed commands only, no shell",
  no_ssh_tunnel: "No grant allows a tunnel to the SSH port",
};

/** Why enforcing would refuse a login, in plain words. */
export const reasonText = (reason: string): string => REASONS[reason] ?? (reason.replace(/_+/g, " ").trim() || "—");

/** "1 kind of login", "3 kinds of login", "at least 500 kinds of login". */
export function kindsOfLogin(findings: readonly LoginFinding[]): string {
  const n = findings.length;
  return `${n >= MOST_FINDINGS ? "at least " : ""}${n} kind${n === 1 ? "" : "s"} of login`;
}
