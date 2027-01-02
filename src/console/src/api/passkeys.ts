// Your passkeys (`/api/v1/me/passkeys`). The WebAuthn ceremony itself lives
// in `lib/webauthn.ts`.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { errorText } from "../lib/errors";
import { createPasskey } from "../lib/webauthn";
import { ApiError, api, get, post } from "./client";
import type { MutationCallbacks } from "./mutation";

type Json = Record<string, unknown>;

const obj = (v: unknown): Json => (v && typeof v === "object" ? (v as Json) : {});
const str = (v: unknown) => (typeof v === "string" ? v : undefined);

export interface PasskeyInfo {
  id: string;
  name: string;
  created_at?: number | null;
  last_used_at?: number | null;
}

export interface PasskeyList {
  /** False when the server has no passkey endpoints (older release). */
  available: boolean;
  items: PasskeyInfo[];
  /** A failed request, other than "not available". */
  error?: string;
}

/** Options for `getPasskey` before anyone is signed in: a sign-in or a password reset. */
export const beginPasskey = () => post<unknown>("/api/v1/auth/passkey/begin");

const PASSKEYS_KEY = ["me", "passkeys"] as const;

const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** Your passkeys; always a complete list, never throws. */
export const usePasskeys = (enabled = true) =>
  useQuery({
    queryKey: PASSKEYS_KEY,
    enabled,
    staleTime: 30_000,
    queryFn: async (): Promise<PasskeyList> => {
      try {
        const r = await get<unknown>("/api/v1/me/passkeys");
        const items = (Array.isArray(r) ? r : [])
          .map(obj)
          .filter((p) => typeof p.id === "string" && p.id)
          .map((p) => ({ id: p.id as string, name: str(p.name) || "Passkey", created_at: num(p.created_at), last_used_at: num(p.last_used_at) }));
        return { available: true, items };
      } catch (e) {
        if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return { available: false, items: [] };
        return { available: true, items: [], error: errorText(e) };
      }
    },
  });

/** Registers a passkey: begin (with the password when the server asks for one), the browser ceremony, finish. */
export function useAddPasskey(cb?: MutationCallbacks<{ name: string; password?: string }, PasskeyInfo>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ name: n, password: pw }: { name: string; password?: string }) => {
      const options = await post<unknown>("/api/v1/me/passkeys/register/begin", pw ? { password: pw } : undefined);
      const body = await createPasskey(options, n);
      return post<PasskeyInfo>("/api/v1/me/passkeys/register/finish", body);
    },
    onSuccess: (r, args) => {
      cb?.onSuccess?.(r, args);
      void qc.invalidateQueries({ queryKey: PASSKEYS_KEY });
    },
    onError: (e, args) => cb?.onError?.(e, args),
  });
}

/** Renames one of your passkeys. */
export function useRenamePasskey(cb?: MutationCallbacks<{ id: string; name: string }, unknown>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => api("PATCH", `/api/v1/me/passkeys/${encodeURIComponent(id)}`, { name }),
    onSuccess: (r, args) => {
      cb?.onSuccess?.(r, args);
      void qc.invalidateQueries({ queryKey: PASSKEYS_KEY });
    },
    onError: (e, args) => cb?.onError?.(e, args),
  });
}

/** Removes one of your passkeys. */
export function useRemovePasskey(cb?: MutationCallbacks<string, unknown>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api("DELETE", `/api/v1/me/passkeys/${encodeURIComponent(id)}`),
    onSuccess: (r, id) => {
      cb?.onSuccess?.(r, id);
      void qc.invalidateQueries({ queryKey: PASSKEYS_KEY });
    },
    onError: (e, id) => cb?.onError?.(e, id),
  });
}
