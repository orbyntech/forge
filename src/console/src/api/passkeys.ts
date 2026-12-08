// Your passkeys (`/api/v1/me/passkeys`). The WebAuthn ceremony itself lives
// in `lib/webauthn.ts`.

import { useQuery } from "@tanstack/react-query";

import { errorText } from "../lib/errors";
import { ApiError, get } from "./client";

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

export const PASSKEYS_KEY = ["me", "passkeys"] as const;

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
