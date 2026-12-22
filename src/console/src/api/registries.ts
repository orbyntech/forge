// Container registry credentials (D-157). Server:
// `src/forge/crates/apps/forge-server/src/api/registries.rs`. The secret is write-only: the
// list never returns it. Mutations need `registry.manage` and an MFA-verified
// sign-in (the client handles step-up).
import { useQuery } from "@tanstack/react-query";

import { api, get, post } from "./client";
import { useAction } from "./hooks";

export type RegistryKind = "docker_hub" | "ghcr" | "gitlab" | "ecr" | "custom";
export const REGISTRY_KINDS: RegistryKind[] = ["docker_hub", "ghcr", "gitlab", "ecr", "custom"];

export interface Registry {
  id: string;
  workspace_id: string;
  name: string;
  kind: RegistryKind;
  host: string;
  username: string;
  /** Images may be pushed to it from Forge. */
  allow_push: boolean;
  created_by: string;
  created_at?: number;
  updated_at?: number;
  /** Result of the last Test (`ok`, `failed`, …); null when never tested or on older servers. */
  last_status: string | null;
  /** When the last Test ran (epoch ms); null when never. */
  last_checked: number | null;
}

/** `POST /registries/{id}/test`: a login from the server; no secret leaves it. */
interface RegistryTest {
  ok: boolean;
  status: string;
  message: string;
  checked_at: number | null;
}

/**
 * Body of create and update. Update replaces every field, so always send
 * `allow_push` (absent means `false`). On update, omit `secret` to keep the
 * stored one.
 */
export interface RegistryBody {
  name: string;
  kind: RegistryKind;
  host: string;
  username: string;
  secret?: string;
  allow_push: boolean;
}

/** What the registry form holds: the body, with an empty `secret` meaning "keep it". */
export type RegistryForm = Required<RegistryBody>;

/**
 * The create or update body of `form`: trimmed text, `allow_push` always
 * sent (an update without it turns pushes off), and `secret` only when typed.
 */
export function registryBody(form: RegistryForm): RegistryBody {
  const body: RegistryBody = { name: form.name.trim(), kind: form.kind, host: form.host.trim(), username: form.username.trim(), allow_push: form.allow_push };
  if (form.secret) body.secret = form.secret;
  return body;
}

export const registryKeys = {
  all: ["registries"] as const,
};

type Obj = Record<string, unknown>;
const str = (v: unknown) => (typeof v === "string" ? v : "");
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

function normRegistry(v: unknown): Registry {
  const o: Obj = v && typeof v === "object" ? (v as Obj) : {};
  const kind = str(o.kind) as RegistryKind;
  return {
    id: str(o.id),
    workspace_id: str(o.workspace_id),
    name: str(o.name),
    kind: REGISTRY_KINDS.includes(kind) ? kind : "custom",
    host: str(o.host),
    username: str(o.username),
    allow_push: o.allow_push === true,
    created_by: str(o.created_by),
    created_at: num(o.created_at),
    updated_at: num(o.updated_at),
    last_status: str(o.last_status) || null,
    last_checked: num(o.last_checked) ?? null,
  };
}

function normTest(v: unknown): RegistryTest {
  const o: Obj = v && typeof v === "object" ? (v as Obj) : {};
  const ok = o.ok === true;
  return { ok, status: str(o.status) || (ok ? "ok" : "failed"), message: str(o.message), checked_at: num(o.checked_at) ?? null };
}

const enc = encodeURIComponent;

export const useRegistries = () =>
  useQuery({
    queryKey: registryKeys.all,
    queryFn: () => get<unknown>("/api/v1/registries").then((v) => (Array.isArray(v) ? v.map(normRegistry) : [])),
    staleTime: 30_000,
  });

/** 409 when the host is already added; 422 when a Docker Hub entry is not `docker.io`. */
export const useCreateRegistry = () => useAction((b: RegistryBody) => post<unknown>("/api/v1/registries", b), [registryKeys.all]);
export const useUpdateRegistry = () =>
  useAction(({ id, body }: { id: string; body: RegistryBody }) => api<unknown>("PUT", `/api/v1/registries/${enc(id)}`, body), [registryKeys.all]);
export const useDeleteRegistry = () => useAction((id: string) => api<void>("DELETE", `/api/v1/registries/${enc(id)}`), [registryKeys.all]);
/** Tests the stored login from the server; the list refreshes with `last_status`. 404 on an older server. */
export const useTestRegistry = () => useAction((id: string) => post<unknown>(`/api/v1/registries/${enc(id)}/test`).then(normTest), [registryKeys.all]);
