// Agent versions and what an update would do on each node
// (`GET /api/v1/agents/versions`).

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ApiError, api, get, post } from "./client";
import { keys } from "./keys";
import type { MutationCallbacks } from "./mutation";
import type { Job } from "./types";
import { shortId } from "../lib/shortId";

/** What an agent update would do on a node, from the server's verdict. */
export type UpdateVerdict = "will_update" | "needs_reinstall" | "offline" | "ahead" | "current" | "unknown";

/** Why a node cannot self-update, or what to know before it does. */
export type UpdateIssue =
  | "not_linux"
  | "no_agent_build"
  | "no_systemd"
  | "no_curl"
  | "bin_dir_not_writable"
  | "low_disk"
  | "ephemeral_container"
  | "unknown";

export interface AgentVersionRow {
  id: string;
  hostname: string;
  display_name: string | null;
  status: string;
  os: string;
  arch: string;
  agent_version: string;
  outdated: boolean;
  ahead: boolean;
  updatable: boolean;
  verdict: UpdateVerdict;
  /** Why the node needs a reinstall (`needs_reinstall`). */
  reasons: UpdateIssue[];
  /** Notes that do not block the update, such as a container's image layer. */
  warnings: UpdateIssue[];
}

export interface AgentVersions {
  /** The version of the agents on offer. */
  target: string;
  /** The server's own version. */
  server: string;
  outdated: number;
  nodes: AgentVersionRow[];
}

const agentUpdateKeys = {
  versions: ["agent-versions"] as const,
  autoUpdate: ["agent-auto-update"] as const,
};

const VERDICTS: readonly UpdateVerdict[] = ["will_update", "needs_reinstall", "offline", "ahead", "current", "unknown"];
const ISSUES: readonly UpdateIssue[] = ["not_linux", "no_agent_build", "no_systemd", "no_curl", "bin_dir_not_writable", "low_disk", "ephemeral_container"];

type Rec = Record<string, unknown>;
const rec = (v: unknown): Rec => (v && typeof v === "object" && !Array.isArray(v) ? (v as Rec) : {});
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const optStr = (v: unknown): string | null => (typeof v === "string" && v ? v : null);
const num = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);
const issues = (v: unknown): UpdateIssue[] =>
  (Array.isArray(v) ? v : []).map((x) => (ISSUES as readonly unknown[]).includes(x) ? (x as UpdateIssue) : "unknown");

/** An older server sends no verdict: derive a safe one (`unknown` for an outdated node). */
function verdictOf(n: Rec): UpdateVerdict {
  if ((VERDICTS as readonly unknown[]).includes(n.verdict)) return n.verdict as UpdateVerdict;
  if (n.outdated !== true) return "current";
  if (n.status !== "online") return "offline";
  return n.updatable === true ? "unknown" : "needs_reinstall";
}

export function normAgentVersions(raw: unknown): AgentVersions {
  const r = rec(raw);
  const nodes = (Array.isArray(r.nodes) ? r.nodes : [])
    .map(rec)
    .filter((n) => typeof n.id === "string" && n.id)
    .map((n) => ({
      id: str(n.id),
      hostname: str(n.hostname) || shortId(str(n.id)),
      display_name: typeof n.display_name === "string" && n.display_name ? n.display_name : null,
      status: str(n.status) || "unknown",
      os: str(n.os),
      arch: str(n.arch),
      agent_version: str(n.agent_version),
      outdated: n.outdated === true,
      ahead: n.ahead === true,
      updatable: n.updatable === true,
      verdict: verdictOf(n),
      reasons: issues(n.reasons),
      warnings: issues(n.warnings),
    }));
  const outdated = typeof r.outdated === "number" ? r.outdated : nodes.filter((n) => n.outdated).length;
  return { target: str(r.target), server: str(r.server), outdated, nodes };
}

/** Agent versions per node (shared with the Forge updates page). */
export const useAgentVersions = () =>
  useQuery({
    queryKey: agentUpdateKeys.versions,
    queryFn: () => get<unknown>("/api/v1/agents/versions").then(normAgentVersions),
    refetchInterval: 10_000,
  });

/** Plain words for an issue, and what fixes it. */
export const ISSUE_TEXT: Record<UpdateIssue, string> = {
  not_linux: "Self-update is for Linux nodes; reinstall this agent",
  no_agent_build: "This control plane has no agent build for this platform",
  no_systemd: "No systemd on this node; reinstall the agent to update it",
  no_curl: "curl is not installed on this node",
  bin_dir_not_writable: "/usr/local/bin is not writable (read-only root?)",
  low_disk: "Not enough free disk space next to the agent binaries",
  ephemeral_container: "Updates last until the container is recreated",
  unknown: "Reported by a newer agent",
};

// ------------------------------------------------------------------ updates and rollouts

/** What `POST /agents/update` started and refused. */
interface AgentUpdateStarted {
  jobs?: { server_id: string; job_id: string }[];
  refused?: { server_id: string; error: string }[];
}

/** Updates the agents on these nodes now; jobs and versions refresh on success. */
export function useUpdateAgents(cb?: MutationCallbacks<string[], AgentUpdateStarted>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (ids: string[]) => post<AgentUpdateStarted>("/api/v1/agents/update", { server_ids: ids }),
    onSuccess: (r, ids) => {
      cb?.onSuccess?.(r, ids);
      void qc.invalidateQueries({ queryKey: keys.jobs });
      void qc.invalidateQueries({ queryKey: agentUpdateKeys.versions });
    },
    onError: (e, ids) => cb?.onError?.(e, ids),
  });
}

/** What `POST /agents/rollouts` started. */
interface RolloutStarted {
  job?: Job;
  target?: string;
  nodes?: number;
  batches?: number;
}

/** Starts a batched agent rollout; jobs refresh after the caller's `onSuccess` toast. */
export function useStartAgentRollout(cb?: MutationCallbacks<{ server_ids: string[]; batch: number }, RolloutStarted>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (b: { server_ids: string[]; batch: number }) => post<RolloutStarted>("/api/v1/agents/rollouts", b),
    onSuccess: (r, b) => {
      cb?.onSuccess?.(r, b);
      void qc.invalidateQueries({ queryKey: keys.jobs });
    },
    onError: (e, b) => cb?.onError?.(e, b),
  });
}

// ------------------------------------------------------------------ automatic updates

/** Automatic agent updates: the window, the batch size and the last run. */
export interface AutoUpdate {
  enabled: boolean;
  days: string[];
  start: string;
  end: string;
  batch: number;
  timezone: string;
  enabled_by: string | null;
  /** When it was saved, and when rollouts stop relying on that sign-in (epoch ms). */
  enabled_at: number | null;
  expires_at: number | null;
  last_target: string | null;
  last_job: string | null;
  last_error: string | null;
}

/** Weekdays in the order the window picker shows them. */
export const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] as const;

function normAuto(raw: unknown): AutoUpdate {
  const r = rec(raw);
  return {
    enabled: r.enabled === true,
    days: (Array.isArray(r.days) ? r.days : []).filter((d): d is string => typeof d === "string" && (DAYS as readonly string[]).includes(d)),
    start: str(r.start) || "02:00",
    end: str(r.end) || "05:00",
    // Up to 0.0.10 a setting nobody had saved came with 0.
    batch: num(r.batch) || 1,
    timezone: str(r.timezone) || "UTC",
    enabled_by: optStr(r.enabled_by),
    enabled_at: num(r.enabled_at),
    expires_at: num(r.expires_at),
    last_target: optStr(r.last_target),
    last_job: optStr(r.last_job),
    last_error: optStr(r.last_error),
  };
}

/** Automatic-update settings; `null` data when the server has no such endpoint (older server). */
export function useAutoUpdate() {
  return useQuery({
    queryKey: agentUpdateKeys.autoUpdate,
    queryFn: () =>
      get<unknown>("/api/v1/agents/auto-update")
        .then(normAuto)
        .catch((e: unknown) => {
          if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return null;
          throw e;
        }),
    staleTime: 15_000,
    refetchInterval: 60_000,
  });
}

/** Saves the automatic-update window; the cache takes the server's answer. */
export function useSaveAutoUpdate(cb?: MutationCallbacks<AutoUpdate, AutoUpdate>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (a: AutoUpdate) =>
      api<unknown>("PUT", "/api/v1/agents/auto-update", { enabled: a.enabled, days: a.days, start: a.start, end: a.end, batch: a.batch }).then(normAuto),
    onSuccess: (a, args) => {
      qc.setQueryData(agentUpdateKeys.autoUpdate, a);
      cb?.onSuccess?.(a, args);
    },
    onError: (e, args) => cb?.onError?.(e, args),
  });
}
