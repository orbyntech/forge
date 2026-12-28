// Processes on one node (`/api/v1/servers/{id}/processes`): the htop-like
// snapshot the process panel polls, and the signal and priority actions.
import { useMutation, useQuery } from "@tanstack/react-query";

import { post, get } from "./client";
import type { MutationCallbacks } from "./mutation";

/** Columns the node can sort processes by. */
type SortKey = "cpu" | "mem" | "pid" | "time" | "name";

/** One process row. */
export interface Proc {
  pid: number;
  ppid: number | null;
  user: string;
  /** htop letter on Linux; null on Windows. */
  state: string | null;
  /** Percent of one core; `cpuShare` gives the part of the machine. */
  cpu: number;
  mem: number;
  virt: number;
  mem_pct: number;
  /** Seconds since it started. */
  time: number;
  /** Seconds of CPU time used; null from agents before 0.1.9. */
  cpu_time: number | null;
  /** The container's id and the systemd unit it runs in, when the agent says so (Linux). */
  container: string | null;
  unit: string | null;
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
export interface ProcessSnapshot {
  summary: {
    os?: string;
    cpus: number[];
    cpu_total: number;
    /** What all processes together use, in percent of the machine; null from agents before 0.1.9. */
    cpu_processes: number | null;
    /** Null on Windows, which has no load average. */
    load: [number, number, number] | null;
    mem_total: number;
    mem_used: number;
    swap_total: number;
    swap_used: number;
    /** Processes on the node, whatever the filter; null from agents before 0.1.9. */
    processes: number | null;
    tasks: number;
    running: number;
    uptime: number;
  };
  matched: number;
  processes: Proc[];
  actions?: ProcessCapabilities;
}

const n0 = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const str = (v: unknown) => (typeof v === "string" && v ? v : null);
const strs = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);

function normProc(v: unknown): Proc | null {
  const o = (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  if (typeof o.pid !== "number") return null;
  const name = typeof o.name === "string" ? o.name : String(o.pid);
  return {
    pid: o.pid,
    ppid: typeof o.ppid === "number" ? o.ppid : null,
    user: typeof o.user === "string" ? o.user : "",
    state: typeof o.state === "string" ? o.state : null,
    cpu: n0(o.cpu),
    mem: n0(o.mem),
    virt: n0(o.virt),
    mem_pct: n0(o.mem_pct),
    time: n0(o.time),
    cpu_time: num(o.cpu_time),
    container: str(o.container),
    unit: str(o.unit),
    started: n0(o.started),
    nice: typeof o.nice === "number" ? o.nice : null,
    name,
    cmd: typeof o.cmd === "string" && o.cmd ? o.cmd : name,
  };
}

/** Defaults every field of a snapshot, so an older agent or a partial answer still renders. */
function normSnapshot(v: unknown): ProcessSnapshot {
  const o = (v && typeof v === "object" ? v : {}) as Record<string, unknown>;
  const s = (o.summary && typeof o.summary === "object" ? o.summary : {}) as Record<string, unknown>;
  const load = Array.isArray(s.load) && s.load.length === 3 && s.load.every((x) => typeof x === "number") ? (s.load as [number, number, number]) : null;
  const a = o.actions && typeof o.actions === "object" ? (o.actions as Record<string, unknown>) : null;
  const processes = (Array.isArray(o.processes) ? o.processes : []).map(normProc).filter((p): p is Proc => p !== null);
  return {
    summary: {
      os: typeof s.os === "string" ? s.os : undefined,
      cpus: Array.isArray(s.cpus) ? s.cpus.map(n0) : [],
      cpu_total: n0(s.cpu_total),
      cpu_processes: num(s.cpu_processes),
      load,
      mem_total: n0(s.mem_total),
      mem_used: n0(s.mem_used),
      swap_total: n0(s.swap_total),
      swap_used: n0(s.swap_used),
      processes: num(s.processes),
      tasks: n0(s.tasks),
      running: n0(s.running),
      uptime: n0(s.uptime),
    },
    matched: typeof o.matched === "number" ? o.matched : processes.length,
    processes,
    actions: a ? { signals: strs(a.signals), tree: a.tree === true, nice: a.nice === true, priority_classes: strs(a.priority_classes) } : undefined,
  };
}

/** A process's CPU use as a part of the whole machine, so the list adds up to the node's CPU figure. */
export const cpuShare = (cpu: number, cores: number) => cpu / Math.max(1, cores);

/** Most processes a node sends at once. */
const LIMIT = 500;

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
    queryFn: () => get<unknown>(`/api/v1/servers/${serverId}/processes?sort=${sort}&limit=${LIMIT}&filter=${encodeURIComponent(filter)}`).then(normSnapshot),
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
