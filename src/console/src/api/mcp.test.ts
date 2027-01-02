import { describe, expect, it } from "vitest";

import { toApproval } from "./approvals";
import { toMcpStatus } from "./connectors";

describe("toMcpStatus", () => {
  it("reads checks, own waiting counts and the administrator block", () => {
    const st = toMcpStatus({
      enabled: true,
      url: "https://forge.example.com/mcp",
      max_mode: "ask",
      checks: [{ id: "https", ok: true, detail: "served over https" }],
      pending_by_connection: { c1: 2, c2: 0, c3: "x" },
      admin: { preview_tools: true, lifecycle_tools: false, active_connections: 3, pending_approvals: 2 },
    });
    expect(st.enabled).toBe(true);
    expect(st.max_mode).toBe("ask");
    expect(st.checks).toEqual([{ id: "https", ok: true, detail: "served over https" }]);
    expect(st.pending_by_connection).toEqual({ c1: 2 });
    expect(st.admin?.lifecycle_tools).toBe(false);
    expect(st.admin?.active_connections).toBe(3);
  });

  it("treats a missing or malformed body as off, with no admin block", () => {
    const st = toMcpStatus("nonsense");
    expect(st.enabled).toBe(false);
    expect(st.url).toBeNull();
    expect(st.checks).toEqual([]);
    expect(st.pending_by_connection).toEqual({});
    expect(st.admin).toBeNull();
  });
});

describe("toApproval", () => {
  it("keeps the target Forge recorded and the operation key", () => {
    const a = toApproval({
      id: "a1",
      status: "unknown",
      action: "forge_refresh_stack",
      request: { method: "post", uri: "/x", target: { class: "protected", environment: "e1" } },
      operation_key: "k-1",
    });
    expect(a?.status).toBe("unknown");
    expect(a?.request.target).toEqual({ class: "protected", environment: "e1" });
    expect(a?.operation_key).toBe("k-1");
  });

  it("reads the names Forge recorded, and none from an older server", () => {
    const release = { number: 2, description: "fix", artifact: "shop/web:2" };
    const facts = toApproval({ id: "a3", request: { facts: { service: "web", environment: "live", release, serving: { number: "x" } } } })?.request.facts;
    expect(facts).toMatchObject({ service: "web", environment: "live", project: null, release, serving: null });
    expect(toApproval({ id: "a4", request: {} })?.request.facts.service).toBeNull();
  });

  it("has no target when none was recorded", () => {
    expect(toApproval({ id: "a2", status: "pending", request: {} })?.request.target).toBeNull();
  });
});
