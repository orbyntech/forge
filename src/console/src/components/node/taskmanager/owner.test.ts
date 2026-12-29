import { describe, expect, it } from "vitest";

import type { Proc } from "../../../api/processes";
import { owners, protectedWhy, shimId } from "./owner";

const proc = (pid: number, ppid: number | null, name: string, more: Partial<Proc> = {}): Proc => ({ pid, ppid, user: "root", state: "S", cpu: 0, mem: 0, virt: 0, mem_pct: 0, time: 0, cpu_time: null, container: null, unit: null, started: 0, nice: 0, name, cmd: name, ...more });

const svc = { id: "s1", name: "seq", path: "lab-tools / observability" };
const web = { id: "s2", name: "web", path: "storefront / staging" };
const CID = "3f1a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a9c0d2b7e4f8a";
const OTHER = CID.replace(/^3f/, "aa");
const shim = (id: string) => ({ cmd: `/usr/bin/containerd-shim-runc-v2 -namespace moby -id ${id} -address /run/containerd/containerd.sock` });
const idx = {
  containers: [
    { id: CID.slice(0, 12), name: "forge-app-observability-seq" },
    { id: OTHER, name: "registry" },
  ],
  byContainer: new Map([["forge-app-observability-seq", svc]]),
  byUser: new Map([["staging-web", web]]),
};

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
    expect(shimId(shim(CID).cmd)).toBe(CID);
    expect(shimId("/usr/bin/containerd")).toBeUndefined();
  });
});

describe("owners", () => {
  it("goes by the container and the unit the agent reports", () => {
    const o = owners(
      [
        proc(1, 0, "systemd"),
        proc(500, 1, "forge-agent", { unit: "forge-agent.service" }),
        proc(501, 500, "sh", { unit: "forge-agent.service" }),
        proc(600, 1, "dockerd", { unit: "docker.service" }),
        proc(700, 1, "containerd-shim", { ...shim(CID), unit: "containerd.service" }),
        // Its parent is not in the snapshot, and its number means nobody on the node.
        proc(711, 710, "Seq", { container: CID, user: "999" }),
        proc(720, 1, "registry", { container: OTHER }),
        proc(730, 1, "postgres", { container: "beef".repeat(16) }),
        proc(800, 1, "web", { user: "staging-web", unit: "staging-web.service" }),
        proc(900, 1, "bash", { unit: "session-3.scope" }),
        proc(901, 1, "systemd", { unit: "user@1000.service" }),
      ],
      idx,
      false,
    );
    expect(o.get(500)).toMatchObject({ kind: "forge", label: "Orbyn Forge" });
    expect(o.get(501)).toMatchObject({ kind: "system", label: "forge-agent" });
    expect(o.get(600)).toMatchObject({ kind: "system", label: "docker" });
    expect(o.get(700)?.key).toBe("service:s1");
    expect(o.get(711)?.key).toBe("service:s1");
    expect(o.get(720)).toMatchObject({ kind: "container", label: "registry" });
    expect(o.get(730)).toMatchObject({ kind: "container", label: "beefbeefbeef" });
    expect(o.get(800)?.key).toBe("service:s2");
    expect(o.get(900)?.key).toBe(o.get(901)?.key);
    expect(o.get(1)?.label).toBe("systemd");
  });

  it("goes by the parents with an older agent", () => {
    const o = owners([proc(1, 0, "systemd"), proc(500, 1, "forge-agent"), proc(501, 500, "bash"), proc(700, 1, "containerd-shim", shim(CID)), proc(710, 700, "Seq"), proc(711, 710, "worker"), proc(900, 1, "nginx"), proc(901, 900, "nginx"), proc(902, 901, "helper")], idx, false);
    expect(o.get(711)?.key).toBe("service:s1");
    expect(o.get(902)?.label).toBe("nginx");
    expect(o.get(501)).toMatchObject({ kind: "system", label: "bash" });
  });

  it("keeps programs apart on Windows, where the same few processes start them all", () => {
    const o = owners([proc(700, 600, "services.exe"), proc(900, 700, "svchost.exe"), proc(901, 700, "svchost.exe"), proc(902, 700, "sqlservr.exe")], idx, true);
    expect(o.get(900)?.key).toBe(o.get(901)?.key);
    expect(o.get(902)?.label).toBe("sqlservr.exe");
  });

  it("ends when two processes name each other as parent", () => {
    const o = owners([proc(10, 11, "a"), proc(11, 10, "b")], idx, false);
    expect(o.size).toBe(2);
  });
});
