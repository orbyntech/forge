// The command log (D-325): terminals opened through Forge and the commands
// run in them, cursor-paged and newest first, and what a terminal alert rule
// would have matched.

import { type QueryKey, useInfiniteQuery, useMutation, useQuery } from "@tanstack/react-query";

import type { TerminalSpec } from "./alerts";
import { AUDIT_RANGES } from "./audit";
import { ApiError, get, post } from "./client";
import { shortId } from "../lib/shortId";

export const SESSION_KINDS = ["terminal", "container", "exec"] as const;
/** A shell on a node, a shell in a container, or one command on a node. */
export type SessionKind = (typeof SESSION_KINDS)[number];

export interface NamedRef {
  id: string;
  name: string;
}

/** The one command a session was opened for; secrets are masked. */
interface SentCommand {
  /** At most 4,000 characters; `truncated` when there was more. */
  text: string;
  /** Bytes in the whole command, as it was sent. */
  length: number;
  /** SHA-256 (hex) of the whole command after masking. */
  sha256: string;
  truncated: boolean;
  /** It ran in a terminal (`--tty`). */
  tty: boolean;
}

/** How a session ended. */
interface SessionOutcome {
  /** `exited`, `window_closed`, …; `outcomeReason` has the words. */
  reason: string;
  /** `null`: not known, or it was a shell. Never read it as a failure. */
  exit_status: number | null;
  /** Bytes sent to the command, and received from it. */
  bytes_in: number;
  bytes_out: number;
  /** SHA-256 (hex) of the input; left out for a short one, which may be a password. */
  stdin_sha256: string;
}

/** What the session showed, kept as a recording (D-337). */
export interface SessionRecording {
  /** 0 while the session runs. */
  bytes: number;
  /** Why it does not hold everything: `too_large`, `failed` or `server_stopped`; empty when it does. */
  cut: string;
  /** When it is deleted (epoch ms). */
  expires_at: number | null;
}

/** One terminal somebody opened; names are the ones it had then. */
export interface TerminalSession {
  id: string;
  user_id: string;
  person: string;
  kind: SessionKind;
  /** `console`, `cli` or `docker` (the node's Docker API). */
  client: string;
  node: NamedRef;
  /** The account on the node; empty for a container shell through the agent. */
  login: string;
  container: string | null;
  /** The service or stack the container belongs to. */
  service: NamedRef | null;
  /** The container's environment, or every environment that runs on the node. */
  environments: NamedRef[];
  /** Whether the node records the commands. */
  recorded: boolean;
  /** The address the request came from; empty when not known. */
  source_ip: string;
  /** The id of the login grant that covered it; empty without one. */
  login_grant: string;
  /** The id of the request whose approval it used; empty without one. */
  approval: string;
  /** `null` for a shell. */
  sent: SentCommand | null;
  started_at: number;
  ended_at: number | null;
  /** `null` while it is open, and for entries of an older server. */
  outcome: SessionOutcome | null;
  /** `null` when nothing it showed is kept. */
  recording: SessionRecording | null;
}

/** One command, with its terminal. Secrets were masked on the node. */
export interface CommandRow {
  id: string;
  session_id: string;
  at: number;
  command: string;
  directory: string;
  /** The account it ran as. */
  account: string;
  /** Somebody typed it; otherwise another command started it. */
  typed: boolean;
  truncated: boolean;
  /** Commands left out before this one. */
  skipped: number;
  session: TerminalSession;
}

interface Page<T> {
  items: T[];
  /** Sent as `before` for the next, older page; null on the last one. */
  next: string | null;
}

/** What the command log's tabs filter on (also their URL search). */
export interface CommandLogFilter {
  /** Text in the command; for sessions, in the command that was sent. */
  q?: string;
  /** A user id. */
  person?: string;
  /** A node id. */
  node?: string;
  /** An environment id. */
  env?: string;
  kind?: SessionKind;
  /** One terminal session. */
  session?: string;
  /** Also commands that other commands started. Commands only. */
  started?: boolean;
  /** Only sent commands that did not end with 0, or whose result is not known. Sessions only. */
  failed?: boolean;
  /** Only those with a recording, or kept output, that can be watched. Sessions only. */
  recording?: boolean;
  /** A key of `AUDIT_RANGES`, `all`, or undefined for a custom window (`since`/`until`). */
  range?: string;
  since?: number;
  until?: number;
}

const str = (v: unknown) => (typeof v === "string" ? v : "");
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const rec = (v: unknown): Record<string, unknown> => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : {});
const isKind = (v: unknown): v is SessionKind => SESSION_KINDS.some((k) => k === v);

function normRef(v: unknown): NamedRef | null {
  const r = rec(v);
  return str(r.id) ? { id: str(r.id), name: str(r.name) || shortId(str(r.id)) } : null;
}

function normSent(v: unknown): SentCommand | null {
  if (!v) return null;
  const s = rec(v);
  return { text: str(s.text), length: num(s.length), sha256: str(s.sha256), truncated: s.truncated === true, tty: s.tty === true };
}

function normOutcome(v: unknown): SessionOutcome | null {
  if (!v) return null;
  const o = rec(v);
  return {
    reason: str(o.reason),
    exit_status: typeof o.exit_status === "number" && Number.isFinite(o.exit_status) ? o.exit_status : null,
    bytes_in: num(o.bytes_in),
    bytes_out: num(o.bytes_out),
    stdin_sha256: str(o.stdin_sha256),
  };
}

function normRecording(v: unknown): SessionRecording | null {
  if (!v) return null;
  const r = rec(v);
  return { bytes: num(r.bytes), cut: str(r.cut), expires_at: num(r.expires_at) || null };
}

/** Defaults every field, so a partial answer cannot break the page. */
export function normSession(v: unknown): TerminalSession {
  const s = rec(v);
  return {
    id: str(s.id),
    user_id: str(s.user_id),
    person: str(s.person),
    kind: isKind(s.kind) ? s.kind : "terminal",
    client: str(s.client),
    node: normRef(s.node) ?? { id: "", name: "" },
    login: str(s.login),
    container: str(s.container) || null,
    service: normRef(s.service),
    environments: (Array.isArray(s.environments) ? s.environments : []).flatMap((e) => normRef(e) ?? []),
    recorded: s.recorded === true,
    source_ip: str(s.source_ip),
    login_grant: str(s.login_grant),
    approval: str(s.approval),
    sent: normSent(s.sent),
    started_at: num(s.started_at),
    ended_at: num(s.ended_at) || null,
    outcome: normOutcome(s.outcome),
    recording: normRecording(s.recording),
  };
}

/** Defaults every field, like {@link normSession}. */
export function normCommand(v: unknown): CommandRow {
  const c = rec(v);
  return {
    id: str(c.id),
    session_id: str(c.session_id),
    at: num(c.at),
    command: str(c.command),
    directory: str(c.directory),
    account: str(c.account),
    typed: c.typed !== false,
    truncated: c.truncated === true,
    skipped: num(c.skipped),
    session: normSession(c.session),
  };
}

/** Parses the page's URL search; unknown values are dropped. The default window is 24 hours, or all time for one terminal. */
export function parseCommandLogSearch(s: { q?: string; person?: string; node?: string; env?: string; kind?: string; session?: string; started?: boolean; failed?: boolean; recording?: boolean; range?: string; since?: number; until?: number }): CommandLogFilter {
  const range = s.range === "all" || AUDIT_RANGES.some((r) => r.key === s.range) ? s.range : undefined;
  return {
    q: s.q || undefined,
    person: s.person || undefined,
    node: s.node || undefined,
    env: s.env || undefined,
    kind: isKind(s.kind) ? s.kind : undefined,
    session: s.session || undefined,
    started: s.started || undefined,
    failed: s.failed || undefined,
    recording: s.recording || undefined,
    range: range ?? (s.since || s.until ? undefined : s.session ? "all" : "24h"),
    since: range ? undefined : s.since,
    until: range ? undefined : s.until,
  };
}

/** Rows per request; the server allows 500. */
const PAGE_SIZE = 100;

/** The API's query string; a relative window counts back from `now`. */
export function commandLogParams(what: "sessions" | "commands", f: CommandLogFilter, before?: string, now = Date.now()): string {
  const p = new URLSearchParams({ limit: String(PAGE_SIZE) });
  const preset = AUDIT_RANGES.find((r) => r.key === f.range);
  const put = (k: string, v: string | number | undefined) => v && p.set(k, String(v));
  put("since", preset ? now - preset.ms : f.since);
  put("until", preset ? undefined : f.until);
  put("user", f.person);
  put("server", f.node);
  put("environment", f.env);
  put("kind", f.kind);
  put("session", f.session);
  put("q", f.q?.trim());
  if (what === "commands" && f.started) p.set("started", "true");
  if (what === "sessions" && f.failed) p.set("failed", "true");
  if (what === "sessions" && f.recording) p.set("recording", "true");
  put("before", before);
  return p.toString();
}

const commandLogKeys = {
  list: (what: "sessions" | "commands", f: CommandLogFilter) =>
    ["command-log", what, f.q?.trim() ?? "", f.person ?? "", f.node ?? "", f.env ?? "", f.kind ?? "", f.session ?? "", !!f.started, !!f.failed, !!f.recording, f.range ?? "", f.since ?? 0, f.until ?? 0] as const,
  session: (id: string | undefined) => ["command-log", "session", id ?? ""] as const,
};

const retry = (n: number, e: Error) => !(e instanceof ApiError && e.status < 500) && n < 2;

function usePages<T>(what: "sessions" | "commands", queryKey: QueryKey, f: CommandLogFilter, norm: (v: unknown) => T, everyMs: number | false) {
  return useInfiniteQuery({
    queryKey,
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }): Promise<Page<T>> => {
      const r = rec(await get<unknown>(`/api/v1/command-log/${what}?${commandLogParams(what, f, pageParam)}`));
      return { items: (Array.isArray(r.items) ? r.items : []).map(norm), next: str(r.next) || null };
    },
    getNextPageParam: (last) => last.next ?? undefined,
    refetchInterval: everyMs,
    staleTime: 10_000,
    retry,
  });
}

/** Matching commands, newest first; `live` polls every 5 s. */
export const useCommands = (f: CommandLogFilter, live: boolean) => usePages("commands", commandLogKeys.list("commands", f), f, normCommand, live ? 5_000 : false);

/** Matching terminals, newest first; refreshed so that open ones show their end, and every 5 s with `live`. */
export const useTerminalSessions = (f: CommandLogFilter, live = false) => usePages("sessions", commandLogKeys.list("sessions", f), f, normSession, live ? 5_000 : 30_000);

/** One terminal by id; null when the log does not have it. */
export const useTerminalSession = (id: string | undefined) =>
  useQuery({
    queryKey: commandLogKeys.session(id),
    enabled: !!id,
    queryFn: async (): Promise<TerminalSession | null> => {
      const r = rec(await get<unknown>(`/api/v1/command-log/sessions?${commandLogParams("sessions", { session: id, range: "all" })}`));
      return Array.isArray(r.items) && r.items[0] ? normSession(r.items[0]) : null;
    },
    refetchInterval: (q) => (q.state.data && !q.state.data.ended_at ? 30_000 : false),
    retry,
  });

/** What a `terminal.command` rule would have matched. */
export interface RulePreview {
  /** How many of the latest commands were compared. */
  compared: number;
  matched: number;
  /** The latest matches, at most ten. */
  examples: CommandRow[];
}

/** Tries a rule's condition on the latest commands; changes nothing. */
export const usePreviewRule = () =>
  useMutation({
    mutationFn: async (spec: TerminalSpec): Promise<RulePreview> => {
      const r = rec(await post<unknown>("/api/v1/command-log/preview", { spec }));
      return { compared: num(r.compared), matched: num(r.matched), examples: (Array.isArray(r.examples) ? r.examples : []).map(normCommand) };
    },
  });
