import { describe, expect, it } from "vitest";

import type { Proc } from "../../../api/processes";
import { PROTECTED_KEY, owners, protectedWhy, shimId } from "./owner";

const proc = (pid: number, ppid: number | null, name: string, user = "root", cmd = name): Proc => ({ pid, ppid, user, state: "S", cpu: 0, mem: 0, virt: 0, mem_pct: 0, time: 0, started: 0, nice: 0, name, cmd });

const svc = { id: "s1", name: "seq", path: "lab-tools / observability" };
const web = { id: "s2", name: "web", path: "storefront / staging" };
const CID = "3f1a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a";

describe("protectedWhy", () => {
  it("mirrors the agent's rules", () => {
    expect(protectedWhy({ pid: 1, ppid: 0, name: "systemd" }, false)).toBeDefined();
    expect(protectedWhy({ pid: 40, ppid: 2, name: "kworker/0:1" }, false)).toBeDefined();
    expect(protectedWhy({ pid: 900, ppid: 1, name: "forge-agent" }, false)).toBeDefined();
    expect(protectedWhy({ pid: 901, ppid: 1, name: "sshd" }, false)).toBeUndefined();
    expect(protectedWhy({ pid: 4, ppid: 0, name: "System" }, true)).toBeDefined();
  });
});

describe("shimId", () => {
  it("reads the container id of a shim", () => {
    expect(shimId(`/usr/bin/containerd-shim-runc-v2 -namespace moby -id ${CID} -address /run/containerd/containerd.sock`)).toBe(CID);
    expect(shimId("/usr/bin/containerd")).toBeUndefined();
  });
});

describe("owners", () => {
  it("groups by protected, service (container and native user) and system", () => {
    const procs = [
      proc(1, 0, "systemd"),
      proc(500, 1, "forge-agent"),
      proc(600, 1, "dockerd"),
      proc(700, 1, "containerd-shim", "root", `/usr/bin/containerd-shim-runc-v2 -namespace moby -id ${CID}`),
      proc(710, 700, "Seq"),
      proc(711, 710, "worker"),
      proc(800, 1, "web", "staging-web"),
      proc(900, 1, "cron"),
      proc(901, 500, "bash"),
    ];
    const o = owners(procs, { containers: [{ id: CID.slice(0, 12), name: "forge-app-observability-seq" }], byContainer: new Map([["forge-app-observability-seq", svc]]), byUser: new Map([["staging-web", web]]) }, false);
    expect(o.get(1)?.key).toBe(PROTECTED_KEY);
    expect(o.get(500)?.key).toBe(PROTECTED_KEY);
    expect(o.get(700)?.service?.name).toBe("seq");
    expect(o.get(711)?.service?.name).toBe("seq");
    expect(o.get(800)?.service?.name).toBe("web");
    expect(o.get(900)?.kind).toBe("system");
    expect(o.get(600)?.kind).toBe("system");
    expect(o.get(901)?.kind).toBe("system");
  });
});
