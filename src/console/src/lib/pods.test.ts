import { describe, expect, it } from "vitest";

import type { ReleaseSlot } from "../api/slots";
import type { Service, ServiceInstance } from "../api/types";
import { buildTree } from "./explorerTree";
import { rolling } from "./pods";

const slot = (name: string, release: number, weight: number, state: string, server = "n1"): ReleaseSlot => ({ service_id: "s", server_id: server, slot: name, release_number: release, weight, state, ports: {}, updated_at: 0 });
const inst = (over: Partial<ServiceInstance> = {}): ServiceInstance => ({ service_id: "s", server_id: "n1", role: "active", status: "deployed", state: "running", last_job_id: null, last_error: null, updated_at: 0, ...over });

const service = (slots: ReleaseSlot[], instances = [inst()], over: Partial<Service> = {}) => {
  const a = { id: "s", workspace_id: "w", environment_id: "e", name: "api", runtime: "container", spec: {}, env: [], created_at: 0, updated_at: 0, adopted_from: null, instances, slots, ...over } as unknown as Service;
  const env = { id: "e", name: "prod", project_id: null, cluster_id: null, protected: false } as unknown as Parameters<typeof buildTree>[1][number];
  const node = { id: "n1", hostname: "lab-a", status: "online" } as unknown as Parameters<typeof buildTree>[3][number];
  const s = buildTree([], [env], [a], [node])[0]?.envs[0]?.services[0];
  if (!s) throw new Error("no service");
  return s;
};
const look = (s: ReturnType<typeof service>) => s.pods.map((p) => [p.name, p.tone, p.state, p.serving, p.busy]);

describe("podsOf", () => {
  it("shows one pod for a service deployed in place", () => {
    const s = service([]);
    expect(look(s)).toEqual([["forge-app-prod-api", "ok", "running", true, false]]);
    expect(rolling([])).toBe(false);
  });

  it("keeps the old pod green while the new one starts next to it", () => {
    const s = service([slot("a", 2, 0, "starting"), slot("", 0, 100, "ready")], [inst({ status: "deploying" })]);
    expect(look(s)).toEqual([
      ["forge-app-prod-api", "ok", "running", true, false],
      ["forge-app-prod-api--a", "warn", "starting", false, true],
    ]);
    expect([s.rollout, s.health]).toEqual(["deploying", "ok"]);
    expect(rolling(s.service.slots)).toBe(true);
  });

  it("follows the traffic to the new pod", () => {
    expect(look(service([slot("a", 2, 100, "ready"), slot("b", 3, 0, "ready")])).at(1)).toEqual(["forge-app-prod-api--b", "ready", "ready", false, true]);
    expect(look(service([slot("a", 2, 0, "ready"), slot("b", 3, 100, "ready")])).at(0)).toEqual(["forge-app-prod-api--a", "off", "draining", false, true]);
    const done = service([slot("b", 3, 100, "ready")]);
    expect(look(done)).toEqual([["forge-app-prod-api--b", "ok", "running", true, false]]);
    expect([done.rollout, rolling(done.service.slots)]).toEqual(["idle", false]);
  });

  it("a new pod that fails is red and leaves the service running", () => {
    const s = service([slot("a", 2, 100, "ready"), slot("b", 3, 0, "failed")], [inst({ status: "failed", last_error: "pull" })]);
    expect(s.pods.map((p) => p.tone)).toEqual(["ok", "bad"]);
    expect([s.rollout, s.health]).toEqual(["idle", "ok"]);
  });

  it("tells a stop on purpose from a crash", () => {
    expect(service([], [inst({ state: "exited", desired: "stopped" })]).pods[0]?.tone).toBe("off");
    expect(service([], [inst({ state: "exited" })]).pods[0]?.tone).toBe("bad");
    const fresh = service([], [inst({ status: "pending", state: null })]);
    expect([fresh.pods[0]?.pending, fresh.rollout]).toEqual([true, "idle"]);
  });

  it("names the pods of daemons and adopted containers", () => {
    expect(service([slot("a", 1, 100, "ready")], [inst({ state: "active" })], { runtime: "systemd" }).pods[0]?.name).toBe("forge-app-prod-api--a.service");
    expect(service([], [inst()], { adopted_from: "shop-api" }).pods[0]?.name).toBe("shop-api");
  });
});
