// Requests that other people decide (D-336): a command, a shell or more time
// on a node, and the uses of break-glass (`/api/v1/remote-access/*`). The
// command of a request is untrusted text: shown, never interpreted.
import { type QueryKey, useQuery } from "@tanstack/react-query";

import { ApiError, get, post } from "./client";
import { useAction } from "./hooks";
import { type Named, toNamed } from "./loginGrants";

const enc = encodeURIComponent;
const BASE = "/api/v1/remote-access";
/** The most the server lists. */
export const MOST_REQUESTS = 200;

// ------------------------------------------------------------------ types

interface RemoteDecision {
  by: Named;
  approve: boolean;
  note: string;
  at: number | null;
}

/** Approvals that one rule asks for. */
export interface RemoteNeed {
  rule: string;
  approvers: number;
  /** Only people of this group count. */
  group: Named | null;
}

export interface RemoteRequest {
  id: string;
  /** `command`, `shell`, `container` or `extension`; a newer server may send others. */
  kind: string;
  /** `pending`, `approved`, `used`, `denied`, `cancelled` or `expired`. */
  status: string;
  requester: Named;
  node: Named | null;
  environments: Named[];
  /** One of the environments is protected. */
  protected: boolean;
  account: string;
  container: string;
  /** Secrets are masked, and characters that cannot be seen written out. `null`: there is none. */
  command: string | null;
  /** It holds characters that cannot be seen, or letters that look like others. */
  unusual_characters: boolean;
  command_sha256: string;
  stdin_bytes: number;
  stdin_sha256: string;
  /** The command gets a terminal, so its input is typed later. */
  tty: boolean;
  /** How long an approved shell may stay open, or an extension lasts. */
  minutes: number | null;
  reason: string;
  needs: RemoteNeed[];
  decisions: RemoteDecision[];
  /** You can decide it now. */
  yours: boolean;
  /** Why you cannot, in words. */
  not_yours: string;
  created_at: number | null;
  /** When it ends without an answer; once approved, when it must be used. */
  expires_at: number | null;
  settled_at: number | null;
  used_at: number | null;
  /** The terminal session that used it. */
  session: string;
}

/** One use of break-glass. */
export interface BreakGlass {
  /** The terminal session. */
  session: string;
  user: Named;
  node: Named;
  account: string;
  kind: string;
  command: string | null;
  reason: string;
  at: number | null;
  reviewed_by: Named | null;
  reviewed_at: number | null;
  note: string;
}

// ------------------------------------------------------------------ normalizers

type Obj = Record<string, unknown>;
const obj = (x: unknown): Obj => (x && typeof x === "object" && !Array.isArray(x) ? (x as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** One request; `null` without an id. */
export function normRequest(raw: unknown): RemoteRequest | null {
  const o = obj(raw);
  const id = str(o.id);
  if (!id) return null;
  return {
    id,
    kind: str(o.kind),
    status: str(o.status),
    requester: toNamed(o.requester),
    node: o.node ? toNamed(o.node) : null,
    environments: arr(o.environments).map(toNamed),
    protected: o.protected === true,
    account: str(o.account),
    container: str(o.container),
    command: typeof o.command === "string" ? o.command : null,
    unusual_characters: o.unusual_characters === true,
    command_sha256: str(o.command_sha256),
    stdin_bytes: num(o.stdin_bytes) ?? 0,
    stdin_sha256: str(o.stdin_sha256),
    tty: o.tty === true,
    minutes: num(o.minutes),
    reason: str(o.reason),
    needs: arr(o.needs).map((x) => {
      const n = obj(x);
      return { rule: str(n.rule), approvers: num(n.approvers) ?? 1, group: n.group ? toNamed(n.group) : null };
    }),
    decisions: arr(o.decisions).map((x) => {
      const d = obj(x);
      return { by: toNamed(d.by), approve: d.approve === true, note: str(d.note), at: num(d.at) };
    }),
    yours: o.yours === true,
    not_yours: str(o.not_yours),
    created_at: num(o.created_at),
    expires_at: num(o.expires_at),
    settled_at: num(o.settled_at),
    used_at: num(o.used_at),
    session: str(o.session),
  };
}

const normRequests = (raw: unknown): RemoteRequest[] => arr(raw).flatMap((x) => normRequest(x) ?? []);

/** `GET /break-glass` normalized: rows without a session are dropped. */
export function normBreakGlass(raw: unknown): BreakGlass[] {
  return arr(raw).flatMap((x) => {
    const o = obj(x);
    const session = str(o.session);
    if (!session) return [];
    return [
      {
        session,
        user: toNamed(o.user),
        node: toNamed(o.node),
        account: str(o.account),
        kind: str(o.kind),
        command: typeof o.command === "string" ? o.command : null,
        reason: str(o.reason),
        at: num(o.at),
        reviewed_by: o.reviewed_by ? toNamed(o.reviewed_by) : null,
        reviewed_at: num(o.reviewed_at),
        note: str(o.note),
      },
    ];
  });
}

// ------------------------------------------------------------------ queries

/** Query keys. One prefix, so a decision refreshes lists, counts and details. */
const requestKeys = {
  all: ["remote-requests"] as const,
  list: ["remote-requests", "list"] as const,
  pending: ["remote-requests", "pending"] as const,
  mine: ["remote-requests", "mine"] as const,
  one: (id: string | undefined) => ["remote-requests", "one", id ?? ""] as const,
  breakGlass: (open: boolean) => ["remote-requests", "break-glass", open] as const,
};

const AFTER_CHANGE: QueryKey[] = [requestKeys.all];

const hasStatus = (e: unknown, ...codes: number[]) => e instanceof ApiError && codes.includes(e.status);

interface Listed<T> {
  /** False on a server without requests. */
  available: boolean;
  items: T[];
}

const listed = <T>(path: string, norm: (raw: unknown) => T[]): Promise<Listed<T>> =>
  get<unknown>(`${BASE}${path}`).then(
    (r) => ({ available: true, items: norm(r) }),
    (e: unknown) => {
      if (hasStatus(e, 404, 405)) return { available: false, items: [] };
      throw e;
    },
  );

/** Your requests, and those on nodes where you may approve; the newest first. */
export const useRemoteRequests = () =>
  useQuery({
    queryKey: requestKeys.list,
    retry: false,
    refetchInterval: 10_000,
    staleTime: 5_000,
    queryFn: () => listed(`/requests?limit=${MOST_REQUESTS}`, normRequests),
  });

/** How many requests wait for you, for the menu; 0 when it cannot be read. */
export const useYoursCount = () =>
  useQuery({
    queryKey: requestKeys.pending,
    retry: false,
    refetchInterval: 30_000,
    staleTime: 15_000,
    queryFn: () =>
      listed(`/requests?status=pending&limit=${MOST_REQUESTS}`, normRequests).then(
        (r) => r.items.filter((x) => x.yours).length,
        () => 0,
      ),
  });

/** Your own requests, asked when a held terminal looks for the one it made before. */
export const useMyRequests = (enabled: boolean) =>
  useQuery({
    queryKey: requestKeys.mine,
    enabled,
    retry: false,
    staleTime: 0,
    gcTime: 0,
    queryFn: () => listed(`/requests?mine=true&limit=${MOST_REQUESTS}`, normRequests).then((r) => r.items),
  });

/** One request; `null` when there is none or you may not see it. Polled while it waits. */
export const useRemoteRequest = (id: string | undefined) =>
  useQuery({
    queryKey: requestKeys.one(id),
    enabled: !!id,
    retry: false,
    staleTime: 2_000,
    refetchInterval: (q) => (q.state.data?.status === "pending" || q.state.data?.status === "approved" ? 5_000 : false),
    queryFn: (): Promise<RemoteRequest | null> =>
      get<unknown>(`${BASE}/requests/${enc(id ?? "")}`).then(normRequest, (e: unknown) => {
        if (hasStatus(e, 404)) return null;
        throw e;
      }),
  });

/** Uses of break-glass on nodes where you may approve, and your own; the newest first. */
export const useBreakGlass = (open: boolean) =>
  useQuery({
    queryKey: requestKeys.breakGlass(open),
    retry: false,
    refetchInterval: 30_000,
    staleTime: 10_000,
    queryFn: () => listed(`/break-glass?${open ? "open=true&" : ""}limit=${MOST_REQUESTS}`, normBreakGlass),
  });

// ------------------------------------------------------------------ mutations

/** Approves or denies (`remote.approve` on the node; the client asks for the second factor). */
export const useDecideRequest = () =>
  useAction(({ id, approve, note }: { id: string; approve: boolean; note: string }) => post<unknown>(`${BASE}/requests/${enc(id)}/${approve ? "approve" : "deny"}`, note ? { note } : {}).then(normRequest), AFTER_CHANGE);

/** Takes your own request back. */
export const useCancelRequest = () => useAction((id: string) => post<unknown>(`${BASE}/requests/${enc(id)}/cancel`), AFTER_CHANGE);

/** Asks for more time on a node whose access window closes, or closed within the last hour (409 without one). */
export const useAskMoreTime = () => useAction((b: { server_id: string; minutes: number; reason: string }) => post<unknown>(`${BASE}/extensions`, b).then(normRequest), AFTER_CHANGE);

/** Closes a break-glass entry with a note (`remote.approve` on the node; not your own). */
export const useReviewBreakGlass = () => useAction(({ session, note }: { session: string; note: string }) => post<unknown>(`${BASE}/break-glass/${enc(session)}/review`, { note }), AFTER_CHANGE);
