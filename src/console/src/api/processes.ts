// Processes on one node (`/api/v1/servers/{id}/processes`): the htop-like
// snapshot the process panel polls, and the signal and priority actions.
import { useMutation, useQuery } from "@tanstack/react-query";

import { post, get } from "./client";
import type { MutationCallbacks } from "./mutation";

/** Columns the node can sort processes by. */
export type SortKey = "cpu" | "mem" | "pid" | "time" | "name";

/** One process row. */
export interface Proc {
  pid: number;
  ppid: number | null;
  user: string;
  /** htop letter on Linux; null on Windows. */
  state: string | null;
  cpu: number;
  mem: number;
  virt: number;
  mem_pct: number;
  time: number;
  /** Start time, epoch seconds: actions name it so a reused PID is never hit. */
  started: number;
  /** Linux only. */
  nice?: number | null;
  name: string;
  cmd: string;
}

/** What the node can do to a process (absent on older agents). */
interface ProcessCapabilities {
  signals: string[];
  tree: boolean;
  nice: boolean;
  priority_classes: string[];
}

/** One poll: the node summary, the matching processes and what may be done to them. */
interface ProcessSnapshot {
  summary: {
    os?: string;
    cpus: number[];
    cpu_total: number;
    /** Null on Windows, which has no load average. */
    load: [number, number, number] | null;
    mem_total: number;
    mem_used: number;
    swap_total: number;
    swap_used: number;
    tasks: number;
    running: number;
    uptime: number;
  };
  matched: number;
  processes: Proc[];
  actions?: ProcessCapabilities;
}

/** Query keys of process snapshots. */
const processKeys = {
  list: (serverId: string, sort: SortKey, filter: string) => ["processes", serverId, sort, filter] as const,
};

/**
 * Polls a node's processes every `interval` ms; `false` stops (and disables)
 * the query, as when the node is offline or the tab hidden. The last snapshot
 * stays while the next sort or filter loads.
 */
export const useProcesses = (serverId: string, sort: SortKey, filter: string, interval: number | false) =>
  useQuery({
    queryKey: processKeys.list(serverId, sort, filter),
    queryFn: () => get<ProcessSnapshot>(`/api/v1/servers/${serverId}/processes?sort=${sort}&limit=150&filter=${encodeURIComponent(filter)}`),
    enabled: interval !== false,
    refetchInterval: interval,
    placeholderData: (prev) => prev,
    retry: false,
  });

/** A signal, with the start time that guards against a reused PID. */
interface SignalBody {
  start_time: number;
  signal: string;
  tree: boolean;
}

/** Signals a process (End task / End process on Windows). */
export function useSignalProcess(serverId: string, cb?: MutationCallbacks<{ pid: number; body: SignalBody }, { affected?: number[] }>) {
  return useMutation({
    mutationFn: ({ pid, body }: { pid: number; body: SignalBody }) => post<{ affected?: number[] }>(`/api/v1/servers/${serverId}/processes/${pid}/signal`, body),
    onSuccess: (r, a) => cb?.onSuccess?.(r, a),
    onError: (e, a) => cb?.onError?.(e, a),
  });
}

/** A nice value (Linux) or a priority class (Windows), with the start time. */
type PriorityBody = { start_time: number; class: string } | { start_time: number; nice: number };

/** Sets a process's nice value or priority class. */
export function useSetProcessPriority(serverId: string, cb?: MutationCallbacks<{ pid: number; body: PriorityBody }, unknown>) {
  return useMutation({
    mutationFn: ({ pid, body }: { pid: number; body: PriorityBody }) => post(`/api/v1/servers/${serverId}/processes/${pid}/priority`, body),
    onSuccess: (r, a) => cb?.onSuccess?.(r, a),
    onError: (e, a) => cb?.onError?.(e, a),
  });
}
