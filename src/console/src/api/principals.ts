// Principals: who created or ran something (`user:<id>`, `system:<task>`),
// as a name a person reads. The server sends a principal either as the
// string `type:id` or as `{ type, id }`; `principalRef` turns both into the
// string, and `describePrincipal` names it from the accounts the viewer may
// list. Viewers who may not list accounts still see their own name, and a
// short id for everyone else, without a request the server would refuse.
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";

import { useMyCapabilities } from "./access";
import { get } from "./client";
import { useMe } from "./hooks";
import { keys } from "./keys";
import { normUsers } from "./users";

/** A principal as the server sends it: `type:id`, `{ type, id }`, or nothing. */
export type PrincipalValue = string | { type?: unknown; id?: unknown } | null | undefined;

/** Any principal shape as the `type:id` string (`""` when there is none). Never shortens the id. */
export function principalRef(v: unknown): string {
  if (typeof v === "string") return v;
  if (v && typeof v === "object") {
    const o = v as Record<string, unknown>;
    const id = typeof o.id === "string" ? o.id : "";
    const type = typeof o.type === "string" ? o.type : "";
    if (id) return type ? `${type}:${id}` : id;
    return type;
  }
  return "";
}

/** Names of the server's own background tasks (`system:<task>`). */
const SYSTEM_NAMES: Record<string, string> = {
  forge: "Forge",
  "tag-watch": "tag watch",
  reconciler: "reconciler",
  upgrade: "Forge upgrade",
  facts: "node facts",
  names: "node names",
  health: "health checks",
  "package-updates": "package updates",
  "ingress-health": "ingress health",
  "file-cleanup": "file cleanup",
};

interface PrincipalLabel {
  kind: "user" | "system" | "agent" | "token" | "other" | "none";
  /** What to show: a person's or service account's name, a task name, or a short id. */
  name: string;
  /** The full `type:id`, for a tooltip and copying; `""` for none. */
  ref: string;
}

const shortId = (id: string) => id.slice(0, 8);
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Names a principal from `names` (user id to display name); unknown users show their short id. */
export function describePrincipal(v: unknown, names: ReadonlyMap<string, string>): PrincipalLabel {
  const ref = principalRef(v).trim();
  if (!ref) return { kind: "none", name: "—", ref: "" };

  // A bare id is a user id (some older rows stored only that)
  if (UUID.test(ref)) return { kind: "user", name: names.get(ref) ?? shortId(ref), ref: `user:${ref}` };

  const at = ref.indexOf(":");
  const type = at < 0 ? ref : ref.slice(0, at);
  const rest = at < 0 ? "" : ref.slice(at + 1);
  const id = rest.split(":")[0] ?? "";
  switch (type) {
    case "user":
      return { kind: "user", name: (id && names.get(id)) || (id ? shortId(id) : "user"), ref };
    case "system":
      return { kind: "system", name: SYSTEM_NAMES[rest] ?? (rest ? rest.replace(/[-_]/g, " ") : "Forge"), ref };
    case "agent":
      return { kind: "agent", name: id ? `agent ${shortId(id)}` : "agent", ref };
    case "token":
      return { kind: "token", name: id ? `token ${shortId(id)}` : "token", ref };
    default:
      return { kind: "other", name: rest ? `${type} ${UUID.test(rest) ? shortId(rest) : rest}` : type, ref };
  }
}

/** User id to display name, from `/users` and `/service-accounts` rows (either may be missing or malformed). */
export function principalNameMap(users: unknown, accounts: unknown): Map<string, string> {
  const m = new Map<string, string>();
  if (Array.isArray(accounts)) {
    for (const a of accounts) {
      const o = a && typeof a === "object" ? (a as Record<string, unknown>) : {};
      if (typeof o.id === "string" && o.id && typeof o.name === "string" && o.name) m.set(o.id, o.name);
    }
  }
  for (const u of normUsers(users)) m.set(u.id, u.display_name || u.username || u.email || shortId(u.id));
  return m;
}

/** Fetches a list, `[]` when it fails (no permission, older server): the names are a nicety. */
const listOrEmpty = (path: string, allowed: boolean): Promise<unknown> => (allowed ? get<unknown>(path).catch(() => []) : Promise.resolve([]));

/**
 * Which account lists the viewer may fetch, from `me/capabilities`: `/users`
 * with `user.manage` (it holds the service accounts too), else
 * `/service-accounts` with `access.manage`. Anything looser (fleet view) could
 * be refused for a viewer scoped below the workspace, and every refusal is
 * audited, so other viewers fetch neither.
 */
export function principalLists(caps: { users_manage?: boolean; access_manage?: boolean } | undefined): { users: boolean; accounts: boolean } {
  const users = caps?.users_manage === true;
  return { users, accounts: !users && caps?.access_manage === true };
}

/**
 * Names principals for display. Lists accounts only as `principalLists`
 * allows, so a refused request is never made or audited; the signed-in user
 * is always named. Shared through the query cache and refreshed every few
 * minutes.
 */
export function usePrincipals(): (v: unknown) => PrincipalLabel {
  const me = useMe(false);
  const caps = useMyCapabilities();
  const { users: canUsers, accounts: canAccounts } = principalLists(caps.data);
  const lists = useQuery({
    queryKey: keys.principalNames(canUsers, canAccounts),
    enabled: caps.isSuccess && (canUsers || canAccounts),
    staleTime: 5 * 60_000,
    retry: false,
    queryFn: async () => {
      const [users, accounts] = await Promise.all([listOrEmpty("/api/v1/users", canUsers), listOrEmpty("/api/v1/service-accounts", canAccounts)]);
      return principalNameMap(users, accounts);
    },
  });
  const self = me.data?.user;
  return useMemo(() => {
    const names = new Map(lists.data ?? []);
    if (self && typeof self.id === "string" && !names.has(self.id)) names.set(self.id, self.display_name || self.username || self.email || shortId(self.id));
    return (v: unknown) => describePrincipal(v, names);
  }, [lists.data, self]);
}
