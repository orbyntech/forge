// Recordings of what a session showed (D-337): the setting of the workspace,
// and one recording as a file.
import { useMutation, useQuery } from "@tanstack/react-query";

import { ApiError, api, get, getText } from "./client";
import { useAction } from "./hooks";

const SETTING = "/api/v1/remote-access/recordings";

/** Where shells are recorded. */
export const RECORD_WHERE = ["nowhere", "protected", "everywhere"] as const;
export type RecordWhere = (typeof RECORD_WHERE)[number];

export interface RecordingPolicy {
  /** `protected`: nodes on which something of a protected environment runs. */
  record: RecordWhere;
  /** 1 to 365. */
  keep_days: number;
  /** A shell that cannot be recorded is refused, or ended. */
  required: boolean;
  /** Space all recordings may take, in GiB, 1 to 10,000; `null` on a server without the limit. */
  max_gb: number | null;
}

/** The setting, and the space recordings take now in bytes (`null`: not known). */
export interface RecordingSettings extends RecordingPolicy {
  used_bytes: number | null;
}

const numOrNull = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** The setting, or `null` when this console does not know a part of it: saving would change that part. */
export function normPolicy(raw: unknown): RecordingSettings | null {
  const o = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const record = RECORD_WHERE.find((r) => r === o.record);
  if (!record || typeof o.keep_days !== "number" || typeof o.required !== "boolean") return null;
  return { record, keep_days: o.keep_days, required: o.required, max_gb: numOrNull(o.max_gb), used_bytes: numOrNull(o.used_bytes) };
}

const policyKey = ["recording-policy"] as const;

/** `available` is false on a server without recordings; other errors surface. */
export const useRecordingPolicy = () =>
  useQuery({
    queryKey: policyKey,
    staleTime: 60_000,
    retry: false,
    queryFn: (): Promise<{ available: boolean; policy: RecordingSettings | null }> =>
      get<unknown>(SETTING).then(
        (r) => ({ available: true, policy: normPolicy(r) }),
        (e: unknown) => {
          if (e instanceof ApiError && (e.status === 404 || e.status === 405)) return { available: false, policy: null };
          throw e;
        },
      ),
  });

/** Needs `remote.rules` on the workspace; the client asks for the second factor. */
export const useSetRecordingPolicy = () => useAction((p: RecordingPolicy) => api<unknown>("PUT", SETTING, { ...p, max_gb: p.max_gb ?? undefined }), [policyKey]);

/**
 * Fetches a recording, only when asked: the server writes each fetch to the
 * audit log, and what it shows can be secret. So this is no query (nothing
 * fetches it again), and nothing of it is kept once the player closes.
 */
export const useRecording = () =>
  useMutation({
    mutationFn: (session: string) => getText(`/api/v1/command-log/sessions/${encodeURIComponent(session)}/recording`, "application/x-asciicast"),
    gcTime: 0,
    retry: false,
  });
