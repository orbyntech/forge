// Which app a process belongs to, for the task manager's groups: Orbyn Forge
// itself, a Forge service (container or native), another container, a system
// service, the people signed in, or the program itself. Pure, so it is unit
// tested.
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

/** The sort of app a process belongs to. */
export type OwnerKind = "service" | "container" | "system" | "forge";

/** The app of one process: its group key and label, and the service when Forge runs it. */
export interface Owner {
  key: string;
  label: string;
  kind: OwnerKind;
  service?: OwnerService;
  /** The container name, for container processes. */
  container?: string;
}

const FORGE: Owner = { key: "forge", label: "Orbyn Forge", kind: "forge" };
const SESSIONS: Owner = { key: "sessions", label: "Signed-in users", kind: "system" };

const isForge = (name: string) => {
  const base = name.trim().toLowerCase().replace(/\.exe$/, "");
  return base === "forge" || base.startsWith("forge-") || base.startsWith("forge_");
};

/**
 * Why the agent refuses to act on a process, mirroring the agent's
 * `protected_reason` (the agent decides; this only labels the row).
 */
export function protectedWhy(p: Pick<Proc, "pid" | "ppid" | "name">, windows: boolean): string | undefined {
  const base = p.name.trim().toLowerCase().replace(/\.exe$/, "");
  if (p.pid === 0) return "PID 0 belongs to the kernel";
  if (isForge(p.name)) return `${p.name} is part of Orbyn Forge; manage it through its service or the node installer`;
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

/** A systemd unit as an app: `nginx.service` is nginx, and every login or user manager is "Signed-in users". */
function unitOwner(unit: string): Owner {
  if (/^(session-|user@)/.test(unit)) return SESSIONS;
  const label = unit.replace(/\.(service|scope)$/, "");
  return { key: `unit:${unit}`, label, kind: "system" };
}

/** The app of every process in the snapshot, by PID. */
export function owners(procs: Proc[], idx: OwnerIndex, windows: boolean): Map<number, Owner> {
  const byPid = new Map(procs.map((p) => [p.pid, p]));
  const out = new Map<number, Owner>();

  const inContainer = (id: string): Owner => {
    const c = idx.containers.find((x) => x.id.startsWith(id) || id.startsWith(x.id));
    if (!c) return { key: `container:${id.slice(0, 12)}`, label: id.slice(0, 12), kind: "container" };
    const svc = idx.byContainer.get(c.name);
    return svc ? { key: `service:${svc.id}`, label: svc.name, kind: "service", service: svc, container: c.name } : { key: `container:${c.name}`, label: c.name, kind: "container", container: c.name };
  };

  const resolve = (p: Proc, seen: Set<number>): Owner => {
    const done = out.get(p.pid);
    if (done) return done;
    if (isForge(p.name)) return FORGE;
    // The shim runs beside its container, not in it, but only for it.
    const id = p.container ?? (p.name.startsWith("containerd-shim") ? shimId(p.cmd) : undefined);
    if (id) return inContainer(id);
    const svc = idx.byUser.get(p.user);
    if (svc) return { key: `service:${svc.id}`, label: svc.name, kind: "service", service: svc };
    if (p.unit) return unitOwner(p.unit);
    // Windows, or an agent before 0.1.9: the program that started it. On
    // Windows nearly everything descends from a few system processes, so
    // there each program stands for itself.
    const parent = windows || p.ppid === null ? undefined : byPid.get(p.ppid);
    if (parent && parent.pid !== 1 && !seen.has(parent.pid) && !isForge(parent.name)) {
      seen.add(p.pid);
      return resolve(parent, seen);
    }
    return { key: `name:${p.name.toLowerCase()}`, label: p.name, kind: "system" };
  };

  for (const p of procs) out.set(p.pid, resolve(p, new Set()));
  return out;
}
