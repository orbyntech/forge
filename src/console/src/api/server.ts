// Server-level settings (D-120, D-167): the optional pinned address, the
// hosts the console answers on, and the
// effective forge.toml values it falls back to. Read: platform-scope roles;
// change: `system.update` on the platform with an MFA-verified session.
import { useQuery } from "@tanstack/react-query";

import type { AssertionBody } from "../lib/webauthn";
import { ApiError, api, get, post } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";
import type { SmtpTls } from "./notifications";
import { settingsKeys } from "./settings";

/** Where the address links use comes from: pinned (setting or forge.toml), or the last administrator sign-in. */
export type AddressSource = "setting" | "config" | "last_admin" | "none";

export interface PublicAddressView {
  /** The address links use now. */
  effective: string;
  source: AddressSource;
  /** The runtime setting; null when not set. */
  setting: string | null;
  /** `public_url` from forge.toml; null when not set. */
  configured: string | null;
  /** The address an administrator last signed in on (read-only, recorded automatically). */
  last_admin: string | null;
  /** Links use HTTPS (from the effective address's scheme). */
  https: boolean;
  /** Browser origins the WebSocket and MCP Origin guards accept. */
  allowed_origins: string[];
}

/** The hosts the console answers on (`*` = any). */
export interface AllowedHostsView {
  hosts: string[];
  any: boolean;
}

export interface ServerConfigView {
  public_url: string | null;
  node_public_url: string;
  agent_public_url: string;
  cookie_secure: boolean;
  trusted_proxies: string[];
}

/** Whether system email is set (#57). */
export type SystemEmailStatus = "not_set" | "ready";

/** The SMTP server Forge sends account mail through (password reset links, notices). The password is never returned. */
export interface SystemEmailView {
  status: SystemEmailStatus;
  smtp_host: string | null;
  smtp_port: number | null;
  tls: SmtpTls | null;
  username: string | null;
  password_set: boolean;
  /** The sender (`forge@example.com` or `Forge <forge@example.com>`). */
  from: string | null;
  subject_prefix: string | null;
}

/** System email settings as written. Leave `password` out to keep the stored one (same server and user). */
export interface SystemEmailBody {
  smtp_host: string;
  smtp_port?: number;
  tls: SmtpTls;
  username?: string;
  password?: string;
  from: string;
  subject_prefix?: string;
}

/** The result of a test message. */
export interface SystemEmailTestResult {
  sent: boolean;
  to: string;
  smtp_reply: number | null;
  error: string | null;
}

/** Where the MFA policy comes from: the console setting, or forge.toml and the environment. */
type MfaPolicySource = "setting" | "config";

/** Whether MFA-guarded actions need a verified second factor (D-064). */
interface MfaPolicyView {
  required: boolean;
  source: MfaPolicySource;
  /** `[security] require_mfa` from forge.toml or the environment. */
  configured: boolean;
  /** The console setting; null when not set. */
  setting: boolean | null;
}

/** Which second factors people may set up (D-306). */
export interface MfaMethods {
  totp: boolean;
  passkey: boolean;
}

/** The time zone of the times in emails (D-304). */
export interface TimezoneView {
  /** IANA name, such as `Europe/Amsterdam`. */
  name: string;
  /** The time of the answer, as an email shows it. */
  example: string;
}

export interface ServerSettings {
  public_address: PublicAddressView;
  allowed_hosts: AllowedHostsView;
  /** Absent on servers older than #57. */
  system_email?: SystemEmailView;
  /** Absent on older servers. */
  mfa?: MfaPolicyView;
  /** Absent on older servers. */
  mfa_methods?: MfaMethods;
  /** Absent on older servers. */
  timezone?: TimezoneView;
  config: ServerConfigView;
}

export const serverKeys = {
  all: ["server"] as const,
  settings: () => [...serverKeys.all, "settings"] as const,
  passwordReset: (token: string) => ["password-reset", token] as const,
};

export const useServerSettings = () =>
  useQuery({
    queryKey: serverKeys.settings(),
    queryFn: () => get<ServerSettings>("/api/v1/server/settings"),
    retry: (n, e) => !(e instanceof ApiError && e.status === 403) && n < 2,
    staleTime: 10_000,
  });

export const useSetPublicAddress = () =>
  useAction(
    (value: string) =>
      api<PublicAddressView>("PUT", "/api/v1/server/public-address", { value }),
    [serverKeys.all],
  );

export const useSetTimezone = () =>
  useAction((name: string) => api<TimezoneView>("PUT", "/api/v1/server/timezone", { name }), [serverKeys.all]);

/** Back to UTC. */
export const useClearTimezone = () =>
  useAction(() => api<TimezoneView>("DELETE", "/api/v1/server/timezone"), [serverKeys.all]);

export const useClearPublicAddress = () =>
  useAction(
    () => api<PublicAddressView>("DELETE", "/api/v1/server/public-address"),
    [serverKeys.all],
  );

export const useSetAllowedHosts = () =>
  useAction(
    (hosts: string[]) =>
      api<AllowedHostsView>("PUT", "/api/v1/server/allowed-hosts", { hosts }),
    [serverKeys.all],
  );

export const useResetAllowedHosts = () =>
  useAction(
    () => api<AllowedHostsView>("DELETE", "/api/v1/server/allowed-hosts"),
    [serverKeys.all],
  );

/** Requires MFA for protected actions, or stops requiring it; applies at once. */
export const useSetMfaPolicy = () =>
  useAction(
    (required: boolean) => api<MfaPolicyView>("PUT", "/api/v1/server/mfa", { required }),
    [serverKeys.all, settingsKeys.doc, keys.caps, keys.me],
  );

/** Which second factors people may set up; applies at once. */
export const useSetMfaMethods = () =>
  useAction((methods: MfaMethods) => api<MfaMethods>("PUT", "/api/v1/server/mfa/methods", methods), [serverKeys.all, keys.caps]);

export const useSetSystemEmail = () =>
  useAction(
    (body: SystemEmailBody) => api<SystemEmailView>("PUT", "/api/v1/server/system-email", body),
    [serverKeys.all, keys.caps],
  );

export const useClearSystemEmail = () =>
  useAction(
    () => api<SystemEmailView>("DELETE", "/api/v1/server/system-email"),
    [serverKeys.all, keys.caps],
  );

export const useTestSystemEmail = () =>
  useAction(
    (to?: string) =>
      api<SystemEmailTestResult>("POST", "/api/v1/server/system-email/test", to ? { to } : {}),
    [],
  );

// ------------------------------------------------------------------ password reset (signed out)

/** What a reset link is for. */
export interface ResetLinkInfo {
  login: string;
  /** A code from the authenticator app is needed too. */
  mfa: boolean;
  /** The account's passkey is needed too (then no code is). */
  passkey?: boolean;
}

/** Asks for a reset link; always the same answer, whether or not the account exists. */
export const requestPasswordReset = (body: { login: string; challenge_id?: string; nonce?: string }) =>
  post<{ message: string }>("/api/v1/auth/password-reset", body);

export const useResetLink = (token: string) =>
  useQuery({
    queryKey: serverKeys.passwordReset(token),
    queryFn: () => post<ResetLinkInfo>("/api/v1/auth/password-reset/check", { token }),
    enabled: !!token,
    retry: false,
    staleTime: Infinity,
    refetchInterval: false,
    refetchOnWindowFocus: false,
  });

export const confirmPasswordReset = (body: { token: string; new_password: string; totp?: string; passkey?: AssertionBody }) =>
  post<void>("/api/v1/auth/password-reset/confirm", body);
