// Console access: which areas the signed-in user may open
// (`GET /api/v1/me/capabilities`). Navigation hides what the server would
// refuse; the server still authorizes every request.

import { useQuery } from "@tanstack/react-query";

import { get } from "./client";

/** One flag per gated navigation entry; see the REST reference. */
export interface ConsoleCapabilities {
  /** `view` anywhere, whatever the scope. */
  fleet_view: boolean;
  /** `view` on a service, or on what holds services. */
  services_view: boolean;
  /** `view` on an environment, a project or wider. */
  projects_view: boolean;
  /** `view` on a node, a cluster or wider. */
  infrastructure_view: boolean;
  /** Some node is visible, also through the environment it is assigned to. */
  nodes_view: boolean;
  /** Jobs can be there to see: more than read access to single services. */
  jobs_view: boolean;
  /** `log.read` anywhere. */
  logs_view: boolean;
  /** An AI connector or a request of your own, or `remote.approve` anywhere. */
  approvals: boolean;
  terminal: boolean;
  package_install: boolean;
  software_updates: boolean;
  sftp_access: boolean;
  tunnels: boolean;
  alerts_view: boolean;
  alerts_manage: boolean;
  notifications_manage: boolean;
  /** `audit.read` on the platform or on the workspace's audit log. */
  audit_view: boolean;
  /** `remote.history` on the workspace: everybody's terminals and commands. */
  history_view: boolean;
  /** `remote.replay` on the workspace: watch and download recordings. */
  recordings_view: boolean;
  /** `audit.read` on the platform: the whole log and chain verification. */
  audit_platform: boolean;
  users_manage: boolean;
  access_manage: boolean;
  vault: boolean;
  forge_updates: boolean;
  /** Change analytics settings and restart the managed engine (`analytics.configure`). */
  analytics_configure: boolean;
  /** See the size of the analytics store and run SQL on it (`analytics.query`). */
  analytics_query: boolean;
  plugins: boolean;
  platform_settings: boolean;
  /** The main data store: platform administrators only. */
  data_store: boolean;
}

export type Capability = keyof ConsoleCapabilities;

const FIELDS: Capability[] = [
  "fleet_view",
  "services_view",
  "projects_view",
  "infrastructure_view",
  "nodes_view",
  "jobs_view",
  "logs_view",
  "approvals",
  "terminal",
  "package_install",
  "software_updates",
  "sftp_access",
  "tunnels",
  "alerts_view",
  "alerts_manage",
  "notifications_manage",
  "audit_view",
  "history_view",
  "recordings_view",
  "audit_platform",
  "users_manage",
  "access_manage",
  "vault",
  "forge_updates",
  "analytics_configure",
  "analytics_query",
  "plugins",
  "platform_settings",
  "data_store",
];

/** Nothing allowed: the state before the answer arrives. */
export const NONE = (): ConsoleCapabilities => ({
  fleet_view: false,
  services_view: false,
  projects_view: false,
  infrastructure_view: false,
  nodes_view: false,
  jobs_view: false,
  logs_view: false,
  approvals: false,
  terminal: false,
  package_install: false,
  software_updates: false,
  sftp_access: false,
  tunnels: false,
  alerts_view: false,
  alerts_manage: false,
  notifications_manage: false,
  audit_view: false,
  history_view: false,
  recordings_view: false,
  audit_platform: false,
  users_manage: false,
  access_manage: false,
  vault: false,
  forge_updates: false,
  analytics_configure: false,
  analytics_query: false,
  plugins: false,
  platform_settings: false,
  data_store: false,
});

/** Query keys. Under `["me"]`, so signing in, stepping up or a profile change refreshes them too. */
export const accessKeys = {
  capabilities: ["me", "capabilities"] as const,
};

/** A missing or non-boolean field (older server) counts as not allowed; `history_view` was part of `audit_view` before it had a field. */
export function toCapabilities(x: unknown): ConsoleCapabilities {
  const o = x && typeof x === "object" ? (x as Record<string, unknown>) : {};
  const out: Record<Capability, boolean> = NONE();
  for (const f of FIELDS) out[f] = o[f] === true;
  if (typeof o.history_view !== "boolean") out.history_view = out.audit_view;
  return out;
}

/** The query behind {@link useMyCapabilities}, also asked once right after sign-in. */
export const capabilitiesQuery = {
  queryKey: accessKeys.capabilities,
  queryFn: async () => toCapabilities(await get<unknown>("/api/v1/me/capabilities")),
  staleTime: 60_000,
};

/** The signed-in user's console capabilities. */
export const useMyCapabilities = () => useQuery(capabilitiesQuery);
