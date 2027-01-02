import { describe, expect, it } from "vitest";

import type { Alarm } from "../api/alerts";
import type { EdgeCert } from "../api/ingress";
import type { Environment, Project, Server, Service, ServiceInstance } from "../api/types";
import { needsAttention } from "../components/workloads/status";
import { certState } from "./certificates";
import { buildTree } from "./explorerTree";
import { attention, countStates, envServices, projectRank, serviceState, serviceWhy } from "./overview";

const node = (id: string, status: Server["status"] = "online") => ({ id, hostname: id, status, last_seen_at: 5 }) as unknown as Server;
const inst = (server_id: string, over: Partial<ServiceInstance> = {}): ServiceInstance => ({ service_id: "", server_id, role: "active", status: "deployed", state: "running", last_job_id: null, last_error: null, updated_at: 0, desired: "running", ...over });
const service = (id: string, ...instances: ServiceInstance[]) => ({ id, name: id, environment_id: "e", runtime: "container", spec: {}, slots: [], instances }) as unknown as Service;
const env = { id: "e", name: "production", project_id: "p", cluster_id: null, protected: false } as unknown as Environment;
const project = { id: "p", name: "shop", description: "" } as unknown as Project;
const nodes = [node("lab-a"), node("lab-b", "offline")];
const tree = buildTree(
  [project],
  [env],
  [
    service("api", inst("lab-a")),
    service("web", inst("lab-a"), inst("lab-a2", { state: "exited" })),
    service("worker", inst("lab-a", { state: "missing" })),
    service("search", inst("lab-b")),
    service("cron", inst("lab-a", { state: "exited", desired: "stopped" })),
    service("migrate", inst("lab-a", { state: "completed" })),
  ],
  nodes,
);
const none = { alarms: [], nodes: [], tree: [], certificates: [], siteCertificates: [], disk: new Map<string, number>() };

describe("overview", () => {
  it("gives every service one state, problems first", () => {
    const first = tree[0]?.envs[0];
    expect(first && envServices(first).map((x) => [x.s.name, x.state])).toEqual([
      ["search", "down"],
      ["worker", "down"],
      ["web", "degraded"],
      ["cron", "off"],
      ["api", "ok"],
      ["migrate", "ok"],
    ]);
    expect(tree.map(projectRank)).toEqual([0]);
    expect(countStates(tree)).toEqual({ ok: 2, busy: 0, degraded: 1, down: 2, off: 1, unknown: 0 });
  });

  it("lists a problem once: by its alarm, or by its node", () => {
    const alarm = { id: "al", state: "firing", severity: "critical", title: "Service stopped", resource: { kind: "service", id: "worker" }, server: "lab-a", fired_at: 9 } as unknown as Alarm;
    const got = attention({ ...none, alarms: [alarm], nodes, tree });
    expect(got.map((a) => a.key)).toEqual(["alarm:al", "node:lab-b", "service:web"]);
    expect(got[0]?.detail).toBe("worker · shop / production on lab-a");
    const over = attention({ ...none, alarms: [{ ...alarm, recovering: { since: 10, until: 20 } }], nodes, tree });
    expect(over[0]?.detail).toBe("worker · shop / production on lab-a · recovering");
  });

  it("counts several alarms on one service as one problem", () => {
    const alarm = (id: string, severity: string, on: string, fired_at: number) => ({ id, state: "firing", severity, title: `Rule ${id}`, resource: { kind: "service", id: on }, server: null, fired_at }) as unknown as Alarm;
    const got = attention({ ...none, alarms: [alarm("a", "warning", "worker", 3), alarm("b", "critical", "worker", 9), alarm("c", "major", "web", 5)] });
    expect(got.map((a) => [a.title, a.also, a.since])).toEqual([
      ["Rule b", ["Rule a"], 3],
      ["Rule c", undefined, 5],
    ]);
  });

  it("agrees with the service pages, and sees a failed deploy whose old copies still run", () => {
    const services = buildTree([project], [env], [service("api", inst("lab-a", { status: "failed" })), service("jobs", inst("lab-a", { state: "exited" })), service("web", inst("lab-a"))], nodes)[0]?.envs[0]?.services ?? [];
    expect(services.map((s) => [s.name, serviceState(s), needsAttention(s)])).toEqual([
      ["api", "degraded", true],
      ["jobs", "down", true],
      ["web", "ok", false],
    ]);
    expect(services.map(serviceWhy)[0]).toBe("the last deploy failed");
  });

  it("warns about full disks and certificates before they fail", () => {
    const got = attention({ ...none, nodes: [node("lab-a")], disk: new Map([["lab-a", 91]]), certificates: [{ id: "c1", name: "shop", days_left: 2 }, { id: "c2", name: "blog", days_left: 60 }] });
    expect(got.map((a) => [a.title, a.tone])).toEqual([
      ["Certificate expires in 2 days", "bad"],
      ["lab-a disk is 91% full", "warn"],
    ]);
  });

  it("lists a Let's Encrypt certificate that needs someone, once", () => {
    const cert = (id: string, c: Partial<EdgeCert>) => ({ id: `${id}@lab-a`, siteId: id, name: `${id} on lab-a`, state: certState(c, ["shop.example.com", "www.shop.example.com"], 0) });
    const siteCertificates = [
      cert("fine", { days_left: 60 }),
      cert("soon", { days_left: 9 }),
      cert("stuck", { days_left: 20, renew_error: "refused" }),
      cert("partial", { days_left: 80, uncovered: ["www.shop.example.com"] }),
      cert("alarmed", { days_left: 1 }),
    ];
    const alarm = { id: "al", state: "firing", severity: "major", title: "Certificate not renewed", resource: { kind: "certificate", id: "alarmed@lab-a" }, server: "lab-a", fired_at: 9 } as unknown as Alarm;
    const got = attention({ ...none, nodes: [node("lab-a")], alarms: [alarm], siteCertificates });
    expect(got.map((a) => [a.title, a.detail, a.tone])).toEqual([
      ["Certificate not renewed", "alarmed on lab-a", "bad"],
      ["Certificate does not renew", "stuck on lab-a · 20 days left", "bad"],
      ["Certificate expires in 9 days", "soon on lab-a", "warn"],
      ["Certificate leaves out www.shop.example.com", "partial on lab-a · 80 days left", "warn"],
    ]);
  });
});
