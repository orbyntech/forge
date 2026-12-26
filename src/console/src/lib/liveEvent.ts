// Turns one event of the live socket or its history into a complete
// `LiveEvent`. An older server sends only type, kind, status, step and the
// ids, so every other field has a readable fallback here and nowhere else.
import type { AgentStatus, EventCategory, EventRef, EventSeverity, JobStatus, LiveEvent } from "../api/types";

type Rec = Record<string, unknown>;
const rec = (v: unknown): Rec | null => (v && typeof v === "object" && !Array.isArray(v) ? (v as Rec) : null);
const text = (v: unknown): string | null => (typeof v === "string" && v.trim() ? v.trim() : null);
const ms = (v: unknown): number | null => (typeof v === "number" && Number.isFinite(v) && v > 0 ? v : null);
const oneOf = <T extends string>(v: unknown, all: readonly T[]): T | null => all.find((x) => x === v) ?? null;

export const CATEGORIES = ["deploy", "service", "site", "package", "container", "health", "alert", "certificate", "config", "release", "update", "node", "network", "other"] as const satisfies readonly EventCategory[];
/** Worst first, the order the filter lists them in. */
export const SEVERITIES = ["failure", "warning", "ok", "info"] as const satisfies readonly EventSeverity[];
const JOB_STATUSES: readonly JobStatus[] = ["queued", "running", "succeeded", "failed", "cancelled"];

function ref(v: unknown): EventRef | null {
  const r = rec(v);
  const id = text(r?.id);
  const name = text(r?.name);
  return id && name ? { id, name } : null;
}

/** Readable words for the job kinds of a server that sends no title. */
const KINDS: Record<string, { title: string; category: EventCategory }> = {
  "agent.command": { title: "Node command", category: "other" },
  "agent.update": { title: "Update agent", category: "update" },
  "agent.rollout": { title: "Roll out agent", category: "update" },
  "app.action": { title: "Service action", category: "service" },
  "package.action": { title: "Package change", category: "package" },
  "package.versions": { title: "Look up package versions", category: "package" },
  "node.bootstrap": { title: "Add node", category: "node" },
};

function kindWords(kind: string): string {
  const words = kind.replace(/[._-]+/g, " ").trim();
  return words ? words[0]!.toUpperCase() + words.slice(1) : "Job";
}

const NODE_TITLE: Record<string, string> = { online: "Node came online", offline: "Node went offline", pending: "Node is waiting to join", revoked: "Node access revoked" };

/** One event with every field filled in, or null when `raw` is not an event. */
export function normEvent(raw: unknown, now = Date.now()): LiveEvent | null {
  const r = rec(raw);
  if (!r) return null;
  // Only an older server leaves `at` out; its events are as old as their arrival.
  const at = ms(r.at) ?? now;
  const base = {
    at,
    start: at,
    detail: text(r.detail),
    service: ref(r.service),
    stack: ref(r.stack),
    node: ref(r.node),
    environment: ref(r.environment),
    actor: text(r.actor),
  };
  const category = oneOf(r.category, CATEGORIES);
  const severity = oneOf(r.severity, SEVERITIES);
  const title = text(r.title);

  if (r.type === "job") {
    const jobId = text(r.job_id);
    if (!jobId) return null;
    const kind = text(r.kind) ?? "";
    const status = oneOf(r.status, JOB_STATUSES) ?? "running";
    const created = ms(r.created_at);
    return {
      ...base,
      type: "job",
      id: text(r.id) ?? jobId,
      start: created ?? at,
      category: category ?? KINDS[kind]?.category ?? "other",
      severity: severity ?? (status === "failed" ? "failure" : status === "succeeded" ? "ok" : "info"),
      title: title ?? KINDS[kind]?.title ?? kindWords(kind),
      // Without the flag, node commands are nearly all status polls.
      background: typeof r.background === "boolean" ? r.background : kind === "agent.command",
      job_id: jobId,
      kind,
      status,
      step: text(r.step),
      step_label: text(r.step_label),
      created_at: created,
      started_at: ms(r.started_at),
      finished_at: ms(r.finished_at),
      error: text(r.error),
    };
  }

  if (r.type === "server") {
    const serverId = text(r.server_id);
    if (!serverId) return null;
    const status = text(r.status) ?? "";
    return {
      ...base,
      type: "server",
      id: text(r.id) ?? `server:${serverId}:${at}`,
      category: category ?? "node",
      severity: severity ?? (status === "online" ? "ok" : status === "offline" || status === "revoked" ? "warning" : "info"),
      title: title ?? NODE_TITLE[status] ?? "Node status changed",
      background: r.background === true,
      server_id: serverId,
      status: status as AgentStatus,
    };
  }

  const id = text(r.id);
  if (r.type !== "activity" || !id || !title) return null;
  return { ...base, type: "activity", id, category: category ?? "other", severity: severity ?? "info", title, background: r.background === true };
}

/** The events of a history answer; anything unreadable in it is left out. */
export function normEvents(raw: unknown): LiveEvent[] {
  const list = rec(raw)?.events;
  return (Array.isArray(list) ? list : []).map((e) => normEvent(e)).filter((e) => e !== null);
}
