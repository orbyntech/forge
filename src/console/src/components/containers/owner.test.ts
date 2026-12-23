import { describe, expect, it } from "vitest";

import type { Service } from "../../api/types";
import { resolveOwner } from "./owner";

const envs = { e1: "production", e2: "Test Lab" };
const stacks = [
  { id: "s2", name: "shop", environment_id: "e2" },
  { id: "s1", name: "shop", environment_id: "e1" },
];
// Only the fields the matcher reads.
const worker = { id: "w", name: "shop-worker", environment_id: "e1", runtime: "compose-service", spec: { service: "worker", stack: "shop", stack_id: "s1" } } as unknown as Service;
const compose = (project: string) => ({ "com.docker.compose.project": project, "com.docker.compose.service": "worker" });

describe("resolveOwner", () => {
  it("finds the stack by its compose project, in the right environment", () => {
    expect(resolveOwner("forge-production-shop-worker-1", compose("forge-production-shop"), [], envs, stacks)).toMatchObject({ kind: "stack", id: "s1", service: "worker" });
    expect(resolveOwner("x", compose("forge-test-lab-shop"), [], envs, stacks)).toMatchObject({ kind: "stack", id: "s2" });
  });

  it("prefers the service Forge registered for that part of the stack", () => {
    expect(resolveOwner("x", { ...compose("forge-production-shop"), "forge.stack": "production/shop" }, [worker], envs, stacks)).toMatchObject({ kind: "app", id: "w", stackId: "s1", stackName: "shop" });
  });

  it("does not claim a project that only shares a stack's name", () => {
    expect(resolveOwner("shop-worker-1", compose("shop"), [worker], envs, stacks)).toBeUndefined();
  });
});
