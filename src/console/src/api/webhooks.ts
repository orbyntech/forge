// Deploy webhooks (D-159). Server: `src/forge/crates/apps/forge-server/src/api/webhooks.rs`.
// The list never returns the token or secret; create and rotate return them
// once. Mutations need `webhook.manage` and an MFA-verified sign-in (the client
// handles step-up).
import { useQuery } from "@tanstack/react-query";

import { api, get, post } from "./client";
import { useAction } from "./hooks";

export type WebhookTargetKind = "service" | "stack";
export type WebhookSignature = "none" | "github" | "gitlab" | "forge";
export const WEBHOOK_SIGNATURES: WebhookSignature[] = ["forge", "github", "gitlab", "none"];
export type DeliveryOutcome = "accepted" | "rejected" | "rate_limited" | "failed";

export interface WebhookTarget {
  kind: WebhookTargetKind;
  id: string;
}

export interface Webhook {
  id: string;
  workspace_id: string;
  name: string;
  target: WebhookTarget;
  token_hint: string;
  signature: WebhookSignature;
  tag_pattern: string | null;
  enabled: boolean;
  /** Service account the deliveries run as; null: they run as `created_by`. */
  run_as: string | null;
  created_by: string;
  created_at?: number;
  updated_at?: number;
  last_delivery_at: number | null;
}

/**
 * Create and update body. On update `name`, `tag_pattern`, `enabled` and
 * `run_as` change. PUT is a full replacement: a body without `run_as` makes the
 * webhook run as its creator again. `create_service_account` makes a new
 * account scoped to the target and never comes with `run_as`.
 */
export interface WebhookBody {
  name: string;
  target: WebhookTarget;
  signature: WebhookSignature;
  tag_pattern?: string | null;
  enabled: boolean;
  run_as?: string | null;
  create_service_account?: boolean;
}

/** Who deliveries run as: the person who saves the webhook, an existing service account, or a new one. */
export type WebhookRunAs = { kind: "creator" } | { kind: "account"; id: string } | { kind: "new" };

/** The create/edit form of a webhook. */
export interface WebhookForm {
  name: string;
  signature: WebhookSignature;
  tag_pattern: string;
  enabled: boolean;
  run_as: WebhookRunAs;
}

/** The run-as choice of an existing webhook. */
export const webhookRunAs = (w: Pick<Webhook, "run_as">): WebhookRunAs => (w.run_as ? { kind: "account", id: w.run_as } : { kind: "creator" });

/** Turns the form into a create or update body; always carries the run-as choice. */
export function webhookBody(form: WebhookForm, target: WebhookTarget): WebhookBody {
  const base = { name: form.name.trim(), target, signature: form.signature, tag_pattern: form.tag_pattern.trim() || null, enabled: form.enabled };
  switch (form.run_as.kind) {
    case "new":
      return { ...base, create_service_account: true };
    case "account":
      return { ...base, run_as: form.run_as.id };
    case "creator":
      return { ...base, run_as: null };
  }
}

/** Create and rotate: the token and secret are shown once. `secret` is null for `none`. */
export interface WebhookIssued {
  webhook: Webhook;
  token: string;
  secret: string | null;
}

export interface WebhookDelivery {
  id: string;
  at?: number;
  outcome: DeliveryOutcome;
  reason: string;
  job_id: string | null;
  tag: string | null;
  source_ip: string;
}

export const webhookKeys = {
  all: ["webhooks"] as const,
  deliveries: (id: string) => ["webhooks", "deliveries", id] as const,
};

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" ? (v as Obj) : {});
const str = (v: unknown) => (typeof v === "string" ? v : "");
const optStr = (v: unknown) => (typeof v === "string" && v ? v : null);
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : undefined);
const oneOf = <T extends string>(v: unknown, all: readonly T[], d: T): T => (all.includes(v as T) ? (v as T) : d);

function normWebhook(v: unknown): Webhook {
  const o = obj(v);
  const t = obj(o.target);
  return {
    id: str(o.id),
    workspace_id: str(o.workspace_id),
    name: str(o.name),
    target: { kind: oneOf(t.kind, ["service", "stack"] as const, "service"), id: str(t.id) },
    token_hint: str(o.token_hint),
    signature: oneOf(o.signature, WEBHOOK_SIGNATURES, "none"),
    tag_pattern: optStr(o.tag_pattern),
    enabled: o.enabled !== false,
    run_as: optStr(o.run_as),
    created_by: str(o.created_by),
    created_at: num(o.created_at),
    updated_at: num(o.updated_at),
    last_delivery_at: num(o.last_delivery_at) ?? null,
  };
}

function normIssued(v: unknown): WebhookIssued {
  const o = obj(v);
  return { webhook: normWebhook(o.webhook), token: str(o.token), secret: optStr(o.secret) };
}

function normDelivery(v: unknown, i: number): WebhookDelivery {
  const o = obj(v);
  return {
    id: str(o.id) || `${num(o.at) ?? 0}-${i}`,
    at: num(o.at),
    outcome: oneOf(o.outcome, ["accepted", "rejected", "rate_limited", "failed"] as const, "failed"),
    reason: str(o.reason),
    job_id: optStr(o.job_id),
    tag: optStr(o.tag),
    source_ip: str(o.source_ip),
  };
}

const enc = encodeURIComponent;

/** The public URL a CI system calls. */
export const webhookUrl = (token: string) => `${window.location.origin}/hooks/${token}`;

/** All webhooks of the workspace; filter by target with `select`. */
export const useWebhooks = (target?: WebhookTarget) =>
  useQuery({
    queryKey: webhookKeys.all,
    queryFn: () => get<unknown>("/api/v1/webhooks").then((v) => (Array.isArray(v) ? v.map(normWebhook) : [])),
    select: target ? (rows: Webhook[]) => rows.filter((w) => w.target.kind === target.kind && w.target.id === target.id) : undefined,
    staleTime: 15_000,
    refetchInterval: 30_000,
  });

/** The newest deliveries; polls every 10 s while mounted. */
export const useWebhookDeliveries = (id: string) =>
  useQuery({
    queryKey: webhookKeys.deliveries(id),
    queryFn: () => get<unknown>(`/api/v1/webhooks/${enc(id)}/deliveries`).then((v) => (Array.isArray(v) ? v.map(normDelivery) : [])),
    refetchInterval: 10_000,
    staleTime: 5_000,
  });

export const useCreateWebhook = () => useAction((b: WebhookBody) => post<unknown>("/api/v1/webhooks", b).then(normIssued), [webhookKeys.all]);
export const useUpdateWebhook = () =>
  useAction(({ id, body }: { id: string; body: WebhookBody }) => api<unknown>("PUT", `/api/v1/webhooks/${enc(id)}`, body), [webhookKeys.all]);
export const useRotateWebhook = () => useAction((id: string) => post<unknown>(`/api/v1/webhooks/${enc(id)}/rotate`, {}).then(normIssued), [webhookKeys.all]);
export const useDeleteWebhook = () => useAction((id: string) => api<void>("DELETE", `/api/v1/webhooks/${enc(id)}`), [webhookKeys.all]);
