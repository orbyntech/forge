// Addresses, CPU and memory of a node's containers from the agent's
// `runtime` container operation.

import { useQuery } from "@tanstack/react-query";

import { containerCall } from "./hooks";
import { keys } from "./keys";

/** Most containers one `runtime` call reads (the server's limit). */
export const MAX_RUNTIME_IDS = 100;

/** One container's addresses and resources from the `runtime` operation. */
export interface RuntimeRow {
  id: string;
  running: boolean;
  network_ips: { name: string; ip: string }[];
  cpu_percent?: number;
  memory_bytes?: number;
  memory_limit?: number;
}

const num = (x: unknown) =>
  typeof x === "number" && Number.isFinite(x) ? x : undefined;

/** Normalizes the agent's answer; never throws. */
export function normRuntime(raw: unknown): Map<string, RuntimeRow> {
  const out = new Map<string, RuntimeRow>();
  for (const r of Array.isArray(raw) ? raw : []) {
    if (!r || typeof r !== "object" || typeof r.id !== "string") continue;
    const ips = Array.isArray(r.network_ips)
      ? r.network_ips.filter(
          (n: unknown) =>
            !!n &&
            typeof (n as { ip?: unknown }).ip === "string" &&
            typeof (n as { name?: unknown }).name === "string",
        )
      : [];
    out.set(r.id, {
      id: r.id,
      running: r.running === true,
      network_ips: ips,
      cpu_percent: num(r.cpu_percent),
      memory_bytes: num(r.memory_bytes),
      memory_limit: num(r.memory_limit),
    });
  }
  return out;
}

/**
 * Addresses, CPU and memory of a node's running containers in one call (the
 * `runtime` container operation), instead of an inspect and a stats request
 * per row. Polls every 15 s only while `enabled` (the panel is on screen);
 * React Query pauses it while the browser tab is hidden.
 */
export function useNodeRuntime(
  server: string,
  names: string[],
  enabled: boolean,
): Map<string, RuntimeRow> {
  const ids = [...new Set(names.filter(Boolean))]
    .sort()
    .slice(0, MAX_RUNTIME_IDS);
  const q = useQuery({
    queryKey: keys.containerRuntime(server, ids),
    queryFn: async () => {
      const r = await containerCall<unknown>(server, { op: "runtime", ids });
      return r.status === "succeeded"
        ? normRuntime(r.result)
        : new Map<string, RuntimeRow>();
    },
    enabled: enabled && !!server && ids.length > 0,
    retry: false,
    staleTime: 10_000,
    refetchInterval: 15_000,
    refetchIntervalInBackground: false,
  });
  return q.data ?? EMPTY;
}

const EMPTY = new Map<string, RuntimeRow>();
