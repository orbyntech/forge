// Workspace settings (`/api/v1/settings`) and service accounts
// (`/api/v1/service-accounts`). Mutations take the caller's `onSuccess` and
// `onError` so toasts and form resets stay with the panel that shows them.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { acKeys, apiKeyList, serviceAccountTokensKey } from "./accessControl";
import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";
import type { MutationCallbacks } from "./mutation";
import { shortId } from "../lib/shortId";

const enc = encodeURIComponent;

interface SettingsDoc {
  instance: {
    version: string;
    public_url: string | null;
    node_public_url: string;
    agent_public_url: string;
    cookie_secure: boolean;
    data_dir: string;
  };
  auth: {
    local_passwords: boolean;
    oidc: {
      issuer_url: string;
      client_id: string;
      auto_provision: boolean;
    } | null;
    users: number;
    users_with_mfa: number;
    mfa_required_for: string[];
    /** Whether this server requires MFA (`forge-server mfa on|off`); absent on older servers. */
    mfa_required?: boolean;
    /** `[security] allow_elevated_tokens`; absent on older servers. */
    allow_elevated_tokens?: boolean;
  };
  values: { key: string; value: string }[];
}


/** Query keys of settings and service accounts. */
export const settingsKeys = {
  doc: ["settings"] as const,
  serviceAccounts: keys.serviceAccounts,
};

/** The settings document; the server answers 403 to non-administrators. */
export const useSettings = () =>
  useQuery({
    queryKey: settingsKeys.doc,
    queryFn: () => get<SettingsDoc>("/api/v1/settings"),
    retry: false,
    staleTime: 30_000,
  });

/** Sets a business setting; the settings document refreshes on success. */
export function usePutSetting(cb?: MutationCallbacks<{ key: string; value: string }>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (b: { key: string; value: string }) => api<void>("PUT", `/api/v1/settings/${enc(b.key)}`, { value: b.value }),
    onSuccess: (r, b) => {
      void qc.invalidateQueries({ queryKey: settingsKeys.doc });
      cb?.onSuccess?.(r, b);
    },
    onError: (e, b) => cb?.onError?.(e, b),
  });
}

/** Deletes a business setting; the settings document refreshes on success. */
export function useDeleteSetting(cb?: MutationCallbacks<string>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (k: string) => api<void>("DELETE", `/api/v1/settings/${enc(k)}`),
    onSuccess: (r, k) => {
      cb?.onSuccess?.(r, k);
      void qc.invalidateQueries({ queryKey: settingsKeys.doc });
    },
    onError: (e, k) => cb?.onError?.(e, k),
  });
}

// ------------------------------------------------------------ service accounts

export interface ServiceAccount {
  id: string;
  name: string;
  description: string;
  disabled: boolean;
  owner: string | null;
  owner_inactive: boolean;
  tokens: number;
  last_used_at: number | null;
}

function normAccounts(raw: unknown): ServiceAccount[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((x) => {
    const r = x && typeof x === "object" ? (x as Record<string, unknown>) : {};
    if (typeof r.id !== "string" || !r.id) return [];
    const n = (v: unknown) =>
      typeof v === "number" && Number.isFinite(v) ? v : null;
    return [
      {
        id: r.id,
        name: typeof r.name === "string" && r.name ? r.name : shortId(r.id),
        description: typeof r.description === "string" ? r.description : "",
        disabled: r.disabled === true,
        owner: typeof r.owner === "string" && r.owner ? r.owner : null,
        owner_inactive: r.owner_inactive === true,
        tokens: n(r.tokens) ?? 0,
        last_used_at: n(r.last_used_at),
      },
    ];
  });
}

/** Service accounts; `null` data when the caller may not see them or the server has none (older server). */
export function useServiceAccounts() {
  return useQuery({
    queryKey: settingsKeys.serviceAccounts,
    retry: false,
    staleTime: 15_000,
    queryFn: () =>
      get<unknown>("/api/v1/service-accounts")
        .then(normAccounts)
        .catch((e: unknown) => {
          if (e instanceof ApiError && [403, 404, 405].includes(e.status)) return null;
          throw e;
        }),
  });
}

/** Creates a service account; the list refreshes after the caller's `onSuccess`. */
export function useCreateServiceAccount(cb?: MutationCallbacks<{ name: string; description: string }>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (b: { name: string; description: string }) => post<unknown>("/api/v1/service-accounts", b),
    onSuccess: (_r, b) => {
      cb?.onSuccess?.(undefined, b);
      void qc.invalidateQueries({ queryKey: settingsKeys.serviceAccounts });
    },
    onError: (e, b) => cb?.onError?.(e, b),
  });
}

/** Disables or enables a service account; disabling deletes its tokens. */
export const useSetServiceAccountDisabled = () =>
  useAction(({ id, disabled }: { id: string; disabled: boolean }) => api<unknown>("PATCH", `/api/v1/service-accounts/${enc(id)}`, { disabled }), [settingsKeys.serviceAccounts, keys.users]);

/** Deletes a service account with its tokens and access; the list refreshes after the caller's `onSuccess`. */
export function useDeleteServiceAccount(cb?: MutationCallbacks<ServiceAccount>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (a: ServiceAccount) => api<void>("DELETE", `/api/v1/service-accounts/${enc(a.id)}`),
    onSuccess: (r, a) => {
      cb?.onSuccess?.(r, a);
      void qc.invalidateQueries({ queryKey: settingsKeys.serviceAccounts });
      void qc.invalidateQueries({ queryKey: keys.users });
      void qc.invalidateQueries({ queryKey: acKeys.all });
    },
    onError: (e, a) => cb?.onError?.(e, a),
  });
}

const tokensPath = (accountId: string) => `/api/v1/service-accounts/${enc(accountId)}/tokens`;

/** A service account's tokens. */
export const useServiceAccountTokens = (accountId: string) =>
  useQuery({
    queryKey: serviceAccountTokensKey(accountId),
    queryFn: () => get<unknown>(tokensPath(accountId)).then(apiKeyList),
  });

/** Revokes a service account token; the tokens and the account list refresh after the caller's `onSuccess`. */
export function useRevokeServiceAccountToken(accountId: string, cb?: MutationCallbacks<string>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api<void>("DELETE", `${tokensPath(accountId)}/${enc(id)}`),
    onSuccess: (r, id) => {
      cb?.onSuccess?.(r, id);
      void qc.invalidateQueries({ queryKey: serviceAccountTokensKey(accountId) });
      void qc.invalidateQueries({ queryKey: settingsKeys.serviceAccounts });
    },
    onError: (e, id) => cb?.onError?.(e, id),
  });
}
