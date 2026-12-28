// Login grants (D-333): which accounts people may use on nodes
// (`/api/v1/remote-access/*`). `terminal.open` says who may connect to a
// node; a grant narrows that to accounts and never gives access on its own.
// Every reader normalizes, so a field the server leaves out never breaks a page.
import { useQuery, type QueryKey } from "@tanstack/react-query";

import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";

const enc = encodeURIComponent;
const BASE = "/api/v1/remote-access";

// ------------------------------------------------------------------ types

/** A person, group or place with its name. */
export interface Named {
  /** `user`, `group`, `workspace`, `cluster`, `environment` or `server`. */
  kind: string;
  id: string;
  name: string;
}

/** One login grant: these accounts, on this scope, for this person or group. */
export interface LoginGrant {
  id: string;
  grantee: Named;
  scope: Named;
  accounts: string[];
  /** Also every other account the node reports, except privileged ones. */
  any_account: boolean;
  default_account: string | null;
  /** Only these exact commands, and no shell. Empty: no such limit. */
  commands: string[];
  /** Tunnels to the node's SSH port. */
  ssh_tunnel: boolean;
  expires_at: number | null;
  expired: boolean;
  /** A principal (`user:<id>`). */
  created_by: string;
  created_at: number | null;
}

/** Body of `POST /login-grants`; exactly one of `user` and `group`. */
export interface NewLoginGrant {
  user?: string;
  group?: string;
  /** `kind:id`. */
  scope: string;
  accounts: string[];
  any_account: boolean;
  default_account?: string;
  commands: string[];
  ssh_tunnel: boolean;
  expires_in_minutes?: number;
}

/** `report`: a login without a grant works and is noted. `enforce`: it is refused. */
export type GrantMode = "report" | "enforce";

/** A kind of login (person, node, account, reason) that no grant covered. */
export interface LoginFinding {
  user: Named;
  node: Named;
  /** `""` for a tunnel, where Forge does not see the account. */
  account: string;
  reason: string;
  count: number;
  last_at: number | null;
}

export interface LoginPolicy {
  /** `null` when the server sent a mode this console does not know. */
  mode: GrantMode | null;
  /** The latest first, at most `MOST_FINDINGS`. */
  findings: LoginFinding[];
}

/** The most findings the server lists. */
export const MOST_FINDINGS = 500;

/** What you may use on one node. */
export interface NodeAccess {
  /** The node's name. Without access now, the node may be in no other list. */
  name: string;
  accounts: string[];
  default_account: string | null;
  /** The only commands allowed, when there is such a limit. */
  commands: string[];
  /** Whether an interactive shell is allowed. */
  shell: boolean;
  ssh_tunnel: boolean;
  /** When the access ends by itself (epoch ms); `null` when it does not. */
  ends_at: number | null;
  /** No access now, only when an access window opens: which one, and when. Holds whether or not grants are enforced. */
  closed: string | null;
}

/** Your access to one node. */
export interface MyNodeAccess {
  /** While `false`, every account works. Also `false` on a server without login grants. */
  enforced: boolean;
  /** `null`: you may not open a terminal on the node at all. */
  node: NodeAccess | null;
}

// ------------------------------------------------------------------ normalizers

type Obj = Record<string, unknown>;
const obj = (x: unknown): Obj => (x && typeof x === "object" && !Array.isArray(x) ? (x as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const strs = (v: unknown): string[] => arr(v).filter((x): x is string => typeof x === "string" && x !== "");

/** A person, group or place; the id stands in for a missing name. */
export function toNamed(v: unknown): Named {
  const o = obj(v);
  const id = str(o.id);
  return { kind: str(o.kind), id, name: str(o.name) || id || "—" };
}

/** `GET /login-grants` normalized: rows without an id are dropped. */
export function normLoginGrants(raw: unknown): LoginGrant[] {
  return arr(raw).flatMap((x) => {
    const o = obj(x);
    const id = str(o.id);
    if (!id) return [];
    return [
      {
        id,
        grantee: toNamed(o.grantee),
        scope: toNamed(o.scope),
        accounts: strs(o.accounts),
        any_account: o.any_account === true,
        default_account: str(o.default_account) || null,
        commands: strs(o.commands),
        ssh_tunnel: o.ssh_tunnel === true,
        expires_at: num(o.expires_at),
        expired: o.expired === true,
        created_by: str(o.created_by),
        created_at: num(o.created_at),
      },
    ];
  });
}

/** `GET /login-policy` normalized. */
export function normLoginPolicy(raw: unknown): LoginPolicy {
  const o = obj(raw);
  return {
    mode: o.mode === "report" || o.mode === "enforce" ? o.mode : null,
    findings: arr(o.findings).map((x) => {
      const f = obj(x);
      return { user: toNamed(f.user), node: toNamed(f.node), account: str(f.account), reason: str(f.reason), count: num(f.count) ?? 1, last_at: num(f.last_at) };
    }),
  };
}

function toNodeAccess(n: Obj): NodeAccess {
  return {
    name: toNamed(n.node).name,
    accounts: strs(n.accounts),
    default_account: str(n.default_account) || null,
    commands: strs(n.commands),
    shell: n.shell !== false,
    ssh_tunnel: n.ssh_tunnel === true,
    ends_at: num(n.ends_at),
    closed: str(n.closed) || null,
  };
}

/** `GET /access` normalized to what you have on each node, by node id. */
export function normMyNodes(raw: unknown): Map<string, NodeAccess> {
  return new Map(
    arr(obj(raw).nodes).flatMap((x) => {
      const id = str(obj(obj(x).node).id);
      return id ? [[id, toNodeAccess(obj(x))] as const] : [];
    }),
  );
}

/** `GET /access?server=<server>` normalized to that node. */
export function normMyAccess(raw: unknown, server: string): MyNodeAccess {
  const o = obj(raw);
  return { enforced: o.enforced === true, node: normMyNodes(raw).get(server) ?? null };
}

// ------------------------------------------------------------------ queries

/** Query keys. One prefix, so a change refreshes grants, findings and what you may use. */
const loginGrantKeys = {
  all: ["login-grants"] as const,
  list: ["login-grants", "list"] as const,
  policy: ["login-grants", "policy"] as const,
  nodes: ["login-grants", "nodes"] as const,
  access: (server: string | undefined) => ["login-grants", "access", server ?? ""] as const,
};

const AFTER_CHANGE: QueryKey[] = [loginGrantKeys.all];

/** An older server has no login grants. */
const missing = (e: unknown) => e instanceof ApiError && (e.status === 404 || e.status === 405);

/** The grants the caller may see; `available` is false on a server without them, other errors surface. */
export const useLoginGrants = () =>
  useQuery({
    queryKey: loginGrantKeys.list,
    staleTime: 15_000,
    retry: false,
    queryFn: (): Promise<{ available: boolean; items: LoginGrant[] }> =>
      get<unknown>(`${BASE}/login-grants`).then(
        (r) => ({ available: true, items: normLoginGrants(r) }),
        (e: unknown) => {
          if (missing(e)) return { available: false, items: [] };
          throw e;
        },
      ),
  });

/** Whether grants are enforced, and what enforcing would refuse. Findings come in while people connect, so it polls. */
export const useLoginPolicy = () =>
  useQuery({
    queryKey: loginGrantKeys.policy,
    staleTime: 15_000,
    refetchInterval: 30_000,
    retry: false,
    queryFn: (): Promise<LoginPolicy> =>
      get<unknown>(`${BASE}/login-policy`).then(normLoginPolicy, (e: unknown) => {
        if (missing(e)) return normLoginPolicy(null);
        throw e;
      }),
  });

/**
 * The accounts you may use on `server`, asked again each time a chooser
 * opens. A server without login grants reads as "not enforced"; other
 * errors surface.
 */
export const useMyNodeAccess = (server: string | undefined) =>
  useQuery({
    queryKey: loginGrantKeys.access(server),
    enabled: !!server,
    retry: false,
    queryFn: (): Promise<MyNodeAccess> =>
      get<unknown>(`${BASE}/access?server=${enc(server ?? "")}`).then(
        (r) => normMyAccess(r, server ?? ""),
        (e: unknown) => {
          if (missing(e)) return { enforced: false, node: null };
          throw e;
        },
      ),
  });

/** What you have on every node, for lists of nodes. Access windows open and close by themselves, so it polls. Empty when it cannot be read: the server checks anyway. */
export const useMyNodes = () =>
  useQuery({
    queryKey: loginGrantKeys.nodes,
    staleTime: 15_000,
    refetchInterval: 60_000,
    retry: false,
    queryFn: () => get<unknown>(`${BASE}/access`).then(normMyNodes, () => normMyNodes(null)),
  });

// ------------------------------------------------------------------ mutations

/** Adds a grant (`remote.grant` on the scope; the client asks for the second factor). */
export const useCreateLoginGrant = () => useAction((b: NewLoginGrant) => post<unknown>(`${BASE}/login-grants`, b), AFTER_CHANGE);

/** Removes a grant (`user.manage` on its scope). */
export const useDeleteLoginGrant = () => useAction((id: string) => api<void>("DELETE", `${BASE}/login-grants/${enc(id)}`), AFTER_CHANGE);

/** Starts or stops enforcing (`remote.grant` on the workspace; the client asks for the second factor). */
export const useSetGrantMode = () => useAction((mode: GrantMode) => api<unknown>("PUT", `${BASE}/login-policy`, { mode }), AFTER_CHANGE);
