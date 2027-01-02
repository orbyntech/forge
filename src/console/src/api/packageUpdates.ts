// Package updates: which newer builds the nodes offer for installed packages,
// and what people decided about them. Server:
// `src/forge/crates/apps/forge-server/src/api/package_updates.rs`.
import { useQuery } from "@tanstack/react-query";

import { useMyCapabilities } from "./access";
import { api, get, post } from "./client";
import { useAction } from "./hooks";
import { keys } from "./keys";
import type { Installation, Job, UpdateKind, UpdatePolicy, UpdateRow } from "./types";

const enc = encodeURIComponent;
const KINDS: UpdateKind[] = ["revision", "patch", "minor", "major"];

const str = (v: unknown) => (typeof v === "string" ? v : "");
const text = (v: unknown) => (typeof v === "string" && v ? v : null);
const ms = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v > 0 ? v : null);

/** Completes the rows: an older server sends no notice, hold or migration fields. */
export const normUpdates = (v: unknown): UpdateRow[] =>
  (Array.isArray(v) ? (v as (Partial<UpdateRow> | null)[]) : []).flatMap((r) =>
    r?.installation_id
      ? [
          {
            installation_id: r.installation_id,
            server_id: str(r.server_id),
            package: str(r.package),
            name: str(r.name) || str(r.package),
            line: str(r.line),
            status: str(r.status),
            state: text(r.state),
            manager: str(r.manager),
            os_package: str(r.os_package),
            installed: str(r.installed),
            candidate: str(r.candidate),
            running: str(r.running),
            checked_at: ms(r.checked_at),
            kind: KINDS.find((k) => k === r.kind) ?? null,
            held: r.held === true,
            quiet: r.quiet === true,
            skipped: text(r.skipped),
            snoozed_until: ms(r.snoozed_until),
            previous: text(r.previous),
            needs_migration: r.needs_migration === true,
            update_policy: r.update_policy === "auto_patch" ? "auto_patch" : "notify",
            release_notes: str(r.release_notes),
            upstream: r.upstream ?? null,
          },
        ]
      : [],
  );

export const usePackageUpdates = (enabled = true) =>
  useQuery({
    queryKey: keys.installationUpdates,
    enabled,
    queryFn: () => get<unknown>("/api/v1/package-updates").then(normUpdates),
    refetchInterval: (q) => ((q.state.data ?? []).some((r) => r.status.endsWith("ing")) ? 3000 : 60_000),
  });

/** The update rows for badges and notices: empty while loading, on an error, and for people who may not see updates. */
export function useUpdateRows(): UpdateRow[] {
  const allowed = useMyCapabilities().data?.software_updates === true;
  const rows = usePackageUpdates(allowed).data;
  return allowed && rows ? rows : NO_ROWS;
}
const NO_ROWS: UpdateRow[] = [];

export const useCheckUpdates = () => useAction(() => post<{ checks: number }>("/api/v1/package-updates/check", {}), [keys.jobs]);

/** Updates to exactly `build`. `accept_major` confirms an update that converts data; without it the server answers 409. */
export const useApplyUpdate = () =>
  useAction(
    ({ id, build, accept_major }: { id: string; build: string; accept_major?: boolean }) =>
      post<Job>(`/api/v1/installations/${enc(id)}/update`, accept_major ? { build, accept_major } : { build }),
    [keys.installationsAll, keys.jobs],
  );

/** Goes back to the row's `previous` build. */
export const useRollbackUpdate = () => useAction((id: string) => post<Job>(`/api/v1/installations/${enc(id)}/rollback`, {}), [keys.installationsAll, keys.jobs]);

/** Body of `PUT /installations/{id}/update-notice`. */
type NoticeChange = { action: "skip"; build: string } | { action: "remind_later"; days: number } | { action: "show" };

export const useUpdateNotice = () =>
  useAction(({ id, change }: { id: string; change: NoticeChange }) => api<unknown>("PUT", `/api/v1/installations/${enc(id)}/update-notice`, change), [keys.installationsAll]);

export const useUpdatePolicy = () =>
  useAction(
    ({ id, update_policy }: { id: string; update_policy: UpdatePolicy }) => api<Installation>("PUT", `/api/v1/installations/${enc(id)}/policy`, { update_policy }),
    [keys.installationsAll],
  );
