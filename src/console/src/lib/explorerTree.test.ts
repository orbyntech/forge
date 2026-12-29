import { describe, expect, it } from "vitest";

import type { ServiceInstance } from "../api/types";
import { liveState } from "../components/InstanceState";
import { type CheckStatus, replicaProblems } from "./explorerTree";

const placement = (nodeName: string, i: Partial<ServiceInstance>, check?: CheckStatus) => {
  const instance: ServiceInstance = { service_id: "s", server_id: nodeName, role: "active", status: "deployed", state: "running", last_job_id: null, last_error: null, updated_at: 0, desired: "running", ...i };
  const live = liveState(instance, { status: "online" });
  return { key: nodeName, serverId: nodeName, nodeName, instance, live, check, health: "ok" as const };
};

describe("replicaProblems", () => {
  it("never reports a running replica as not running", () => {
    const p = replicaProblems([placement("lab-c", {}), placement("lab-d", {}, "unhealthy")]);
    expect(p.down).toEqual([]);
    expect(p.failing).toEqual([{ node: "lab-d", check: "unhealthy" }]);
  });

  it("reports stopped and failed replicas as not running", () => {
    const p = replicaProblems([placement("lab-c", { state: "exited" }), placement("lab-d", { status: "failed", state: null })]);
    expect(p.down).toEqual([
      { node: "lab-c", label: "stopped" },
      { node: "lab-d", label: "failed" },
    ]);
  });

  it("skips standby, undeployed, stopped-on-purpose and in-flight placements", () => {
    const p = replicaProblems([
      placement("a", { role: "standby", state: "exited" }),
      placement("b", { status: "pending", state: null }),
      placement("c", { desired: "stopped", state: "exited" }),
      placement("d", { status: "deploying" }),
    ]);
    expect(p).toEqual({ down: [], failing: [] });
  });
});

describe("containers that are gone or done", () => {
  it("a missing container is a problem, a completed task is not", () => {
    const p = replicaProblems([placement("lab-a", { state: "missing" }), placement("lab-b", { state: "completed" })]);
    expect(p.down).toEqual([{ node: "lab-a", label: "missing" }]);
  });
});
