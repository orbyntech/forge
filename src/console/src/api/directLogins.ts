// Accounts that can log in to a node over SSH without Forge (D-338).
import { useQuery } from "@tanstack/react-query";

import { ApiError, get } from "./client";
import { type Named, toNamed } from "./loginGrants";

export interface DirectAccount {
  name: string;
  /** Keys in its `authorized_keys` files; `null` when the server did not say. */
  keys: number | null;
  /** A password works too. */
  password: boolean;
}

export interface DirectNode {
  node: Named;
  /** `null`: the node does not say (not Linux, or an older agent). Never show that as "none". */
  accounts: DirectAccount[] | null;
}

type Obj = Record<string, unknown>;
const obj = (x: unknown): Obj => (x && typeof x === "object" && !Array.isArray(x) ? (x as Obj) : {});

/** `GET /direct-logins` normalized: anything but a list of accounts means that it is not known. */
export function normDirectLogins(raw: unknown): DirectNode[] {
  return (Array.isArray(raw) ? raw : []).flatMap((x) => {
    const o = obj(x);
    const node = toNamed(o.node);
    if (!node.id) return [];
    const accounts = Array.isArray(o.accounts)
      ? o.accounts.map((v): DirectAccount => {
          const a = obj(v);
          return { name: typeof a.name === "string" && a.name ? a.name : "—", keys: typeof a.keys === "number" && Number.isFinite(a.keys) ? a.keys : null, password: a.password === true };
        })
      : null;
    return [{ node, accounts }];
  });
}

/** The nodes where the caller has `user.manage`; `available` is false on an older server. */
export const useDirectLogins = () =>
  useQuery({
    queryKey: ["direct-logins"],
    staleTime: 60_000,
    refetchInterval: 5 * 60_000,
    retry: false,
    queryFn: (): Promise<{ available: boolean; items: DirectNode[] }> =>
      get<unknown>("/api/v1/remote-access/direct-logins").then(
        (r) => ({ available: true, items: normDirectLogins(r) }),
        (e: unknown) => {
          if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return { available: false, items: [] };
          throw e;
        },
      ),
  });
