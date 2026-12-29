// Users (`/api/v1/users`) and your own browser sessions (`/api/v1/me/sessions`).
// Every reader normalizes, so an older server without a field or endpoint
// still renders.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";
import type { User } from "./types";
import { shortId } from "../lib/shortId";

const enc = encodeURIComponent;
type Obj = Record<string, unknown>;
const str = (v: unknown) => (typeof v === "string" && v ? v : null);
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** The name a user signs in with: username, else email. */
export const loginOf = (u: Pick<User, "id" | "username" | "email">) => u.username ?? u.email ?? shortId(u.id);

/** How an account signs in: single sign-on, a password, or (service accounts) API tokens only. */
export type SignIn = "sso" | "password" | "token";

/** How `u` signs in. A service account never signs in interactively, whatever else is set. */
export const signInOf = (u: Pick<User, "kind" | "oidc_subject">): SignIn => (u.kind === "service" ? "token" : u.oidc_subject ? "sso" : "password");

/** `GET /users` normalized: rows without an id are dropped, every field defaulted. */
export function normUsers(raw: unknown): User[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((x: unknown) => {
    const o: Obj = x && typeof x === "object" ? (x as Obj) : {};
    const id = str(o.id);
    if (!id) return [];
    return [
      {
        id,
        username: str(o.username),
        email: str(o.email),
        display_name: typeof o.display_name === "string" ? o.display_name : "",
        disabled: o.disabled === true,
        oidc_subject: str(o.oidc_subject),
        created_at: num(o.created_at) ?? 0,
        last_active: num(o.last_active),
        kind: o.kind === "service" ? ("service" as const) : ("person" as const),
      },
    ];
  });
}

/** Removes every passkey of a user. */
export const useClearPasskeys = () =>
  useMutation({ mutationFn: (id: string) => api<{ removed?: number }>("DELETE", `/api/v1/users/${encodeURIComponent(id)}/passkeys`) });

/** `PATCH /users/{id}`: disable or enable an account, or rename it. A disabled user's sessions and keys stop at once. */
export const useUpdateUser = () =>
  useAction(({ id, ...body }: { id: string; disabled?: boolean; display_name?: string }) => api<unknown>("PATCH", `/api/v1/users/${enc(id)}`, body), [keys.users]);

/** `DELETE /users/{id}`: needs step-up (handled by the client); refused for yourself and the last platform admin. */
export const useDeleteUser = () => useAction((id: string) => api<void>("DELETE", `/api/v1/users/${enc(id)}`), [keys.users, keys.bindings]);

// ------------------------------------------------------------ sessions

/** One of your browser sessions. `id` is not the session token. */
export interface BrowserSession {
  id: string;
  created_at: number | null;
  last_seen: number | null;
  user_agent: string;
  ip: string;
  current: boolean;
}

/** Your sessions; `available` is false on a server without the endpoint. */
interface MySessions {
  available: boolean;
  items: BrowserSession[];
}

const sessionKeys = { mine: ["my-sessions"] as const };

function normSessions(raw: unknown): BrowserSession[] {
  const list = Array.isArray(raw) ? raw : raw && typeof raw === "object" && Array.isArray((raw as Obj).items) ? ((raw as Obj).items as unknown[]) : [];
  return list.flatMap((x) => {
    const o: Obj = x && typeof x === "object" ? (x as Obj) : {};
    const id = str(o.id);
    if (!id) return [];
    return [{ id, created_at: num(o.created_at), last_seen: num(o.last_seen), user_agent: str(o.user_agent) ?? "", ip: str(o.ip) ?? "", current: o.current === true }];
  });
}

/** `GET /me/sessions`, normalized; a 404/405 (older server) reads as unavailable, other errors surface. */
export const useMySessions = () =>
  useQuery({
    queryKey: sessionKeys.mine,
    staleTime: 15_000,
    retry: false,
    queryFn: (): Promise<MySessions> =>
      get<unknown>("/api/v1/me/sessions")
        .then((r) => ({ available: true, items: normSessions(r) }))
        .catch((e: unknown) => {
          if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return { available: false, items: [] };
          throw e;
        }),
  });

/** `DELETE /me/sessions/{id}`: signs that browser out. */
export const useRevokeSession = () => useAction((id: string) => api<void>("DELETE", `/api/v1/me/sessions/${enc(id)}`), [sessionKeys.mine]);

/** Signs this browser out, drops every cached query and reloads the console (back to sign-in). */
export function useSignOut() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => post<unknown>("/api/v1/auth/logout"),
    onSuccess: () => {
      qc.clear();
      location.assign("/");
    },
  });
}
