// Unused node enrollment tokens. Server: `src/forge/crates/apps/forge-server/src/api/enrollment_tokens.rs`.
// The list never carries the secret; creating a token is `useCreateEnrollmentToken`
// in `hooks.ts`. Listing and revoking need `server.enroll` on the token's scope.
import { useQuery } from "@tanstack/react-query";

import { api, get } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";

/** A token that has not enrolled a node and has not expired. */
export interface PendingEnrollmentToken {
  id: string;
  environment_id: string | null;
  cluster_id: string | null;
  /** The expected host name given when it was created. */
  hostname: string | null;
  /** Who created it, as a principal (`user:<id>`). */
  created_by: string;
  expires_at: number;
}

const optStr = (v: unknown) => (typeof v === "string" && v ? v : null);

function toToken(x: unknown): PendingEnrollmentToken[] {
  if (!x || typeof x !== "object") return [];
  const o = x as Record<string, unknown>;
  if (typeof o.id !== "string") return [];
  return [
    {
      id: o.id,
      environment_id: optStr(o.environment_id),
      cluster_id: optStr(o.cluster_id),
      hostname: optStr(o.hostname),
      created_by: typeof o.created_by === "string" ? o.created_by : "",
      expires_at: typeof o.expires_at === "number" ? o.expires_at : 0,
    },
  ];
}

/** Unused, unexpired enrollment tokens the caller may manage. Always an array of normalized items. */
export const usePendingEnrollmentTokens = () =>
  useQuery({
    queryKey: keys.enrollmentTokens,
    queryFn: () => get<unknown>(`/api/v1/enrollment-tokens`).then((r) => (Array.isArray(r) ? r.flatMap(toToken) : [])),
  });

/** Revokes an unused token: it can no longer enroll a node. */
export const useRevokeEnrollmentToken = () =>
  useAction((id: string) => api<void>("DELETE", `/api/v1/enrollment-tokens/${encodeURIComponent(id)}`), [keys.enrollmentTokens, keys.onboardingNodes]);
