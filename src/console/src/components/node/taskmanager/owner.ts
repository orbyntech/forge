// Who owns a process on a node, for the task manager's groups: Forge and the
// system's protected processes, one group per Forge service (container or
// native daemon), or plain System. Pure, so it is unit tested.
import type { Proc } from "../../../api/processes";

/** A Forge service as the task manager knows it: its id, name and `project / env` path. */
export interface OwnerService {
  id: string;
  name: string;
  path: string;
}

/** What the owner lookup needs about the node: containers by id, service per container name, service per Linux user. */
export interface OwnerIndex {
  containers: { id: string; name: string }[];
  byContainer: Map<string, OwnerService>;
  byUser: Map<string, OwnerService>;
}

/** One process's owner: its group key and label, and the service when Forge runs it. */
export interface Owner {
  key: string;
  label: string;
  kind: "protected" | "service" | "container" | "system";
  service?: OwnerService;
  /** The container name, for container processes. */
  container?: string;
}

export const PROTECTED_KEY = "0:protected";
const SYSTEM: Owner = { key: "9:system", label: "System", kind: "system" };

/**
 * Why the agent refuses to act on a process, mirroring the agent's
 * `protected_reason` (the agent decides; this only labels the row).
 */
export function protectedWhy(p: Pick<Proc, "pid" | "ppid" | "name">, windows: boolean): string | undefined {
  const base = p.name.trim().toLowerCase().replace(/\.exe$/, "");
  if (p.pid === 0) return "PID 0 belongs to the kernel";
  if (base === "forge" || base.startsWith("forge-") || base.startsWith("forge_")) return `${p.name} is part of Orbyn Forge; manage it through its service or the node installer`;
  if (windows) {
    if (p.pid === 4 || ["system", "registry", "secure system", "memory compression", "smss", "csrss", "wininit", "services", "lsass", "lsaiso", "winlogon"].includes(base)) return `${p.name} is a Windows system process`;
    return undefined;
  }
  if (p.pid === 1) return "PID 1 is the init system";
  if (p.pid === 2 || p.ppid === 2) return `${p.name} is a kernel thread`;
  return undefined;
}

/** The container id a `containerd-shim` command line names (`-id <id>`), if any. */
export function shimId(cmd: string): string | undefined {
  const m = /(?:^|\s)-id\s+([0-9a-f]{12,64})\b/.exec(cmd);
  return m?.[1];
}

/** Owner of every process in the snapshot, keyed by PID. Ancestors are walked through the snapshot (PID → parent). */
export function owners(procs: Proc[], idx: OwnerIndex, windows: boolean): Map<number, Owner> {
  const byPid = new Map(procs.map((p) => [p.pid, p]));
  const out = new Map<number, Owner>();
  const containerOf = (id: string) => idx.containers.find((c) => c.id.startsWith(id) || id.startsWith(c.id));

  const fromShim = (p: Proc): Owner | undefined => {
    const id = shimId(p.cmd);
    if (!id || !p.name.startsWith("containerd-shim")) return undefined;
    const c = containerOf(id);
    if (!c) return { key: `5:${id}`, label: `container ${id.slice(0, 12)}`, kind: "container" };
    const svc = idx.byContainer.get(c.name);
    return svc ? { key: `1:${svc.id}`, label: svc.name, kind: "service", service: svc, container: c.name } : { key: `5:${c.name}`, label: c.name, kind: "container", container: c.name };
  };

  const resolve = (p: Proc, seen: Set<number>): Owner => {
    const done = out.get(p.pid);
    if (done) return done;
    if (protectedWhy(p, windows)) return { key: PROTECTED_KEY, label: "Forge & system (protected)", kind: "protected" };
    const svc = idx.byUser.get(p.user);
    if (svc) return { key: `1:${svc.id}`, label: svc.name, kind: "service", service: svc };
    const shim = fromShim(p);
    if (shim) return shim;
    const parent = p.ppid !== null ? byPid.get(p.ppid) : undefined;
    if (!parent || seen.has(parent.pid) || parent.pid === 1) return SYSTEM;
    seen.add(p.pid);
    const up = resolve(parent, seen);
    // A child of a protected process (e.g. a shell under the agent) is not protected itself.
    return up.kind === "protected" ? SYSTEM : up;
  };

  for (const p of procs) out.set(p.pid, resolve(p, new Set()));
  return out;
}
