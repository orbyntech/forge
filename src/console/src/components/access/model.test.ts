import { describe, expect, it } from "vitest";

import { type AccessChange, type Assignment, type Profile, applyChanges } from "../../api/accessControl";
import type { RoleBinding } from "../../api/types";
import { normWindow } from "../../api/accessWindows";
import { type Held, standingAccess } from "./model";

const assignment = (id: string, profile_id: string, window: object | null = null): Assignment => ({
  id, user_id: "u1", group_id: null, profile_id, scope: { kind: "server", id: "n1" }, expires_at: null, window: normWindow(window), window_status: null, created_by: "", created_at: 0,
});
const held = (a: Assignment, via = ""): Held => ({ assignment: a, direct: !via, via });
const profile = (id: string, actions: string[]) => ({ id, name: `Role ${id}`, actions }) as Profile;

describe("standingAccess", () => {
  const model = { profileById: new Map([["p1", profile("p1", ["terminal.open"])], ["p2", profile("p2", ["server.read"])]]) };
  const catalog = [{ action: "deploy.run", area: "", label: "", description: "", level: "write" as const, mfa: false, roles: ["operator"] }];

  it("leaves out windows and what is about to go, and counts built-in roles", () => {
    const rows = [held(assignment("a1", "p1", { name: "Night" })), held(assignment("a2", "p1")), held(assignment("a3", "p2"), "via group oncall")];
    const builtins = [{ binding: { role: "operator" } as RoleBinding, direct: false, via: "platform-wide" }];
    expect(standingAccess(rows, builtins, model, catalog, new Set(["a2"]))).toEqual([
      { name: "Role p2 without hours (via group oncall)", actions: ["server.read"] },
      { name: "the built-in role Operator (platform-wide)", actions: ["deploy.run"] },
    ]);
    expect(standingAccess(rows, [], model, catalog).map((s) => s.name)).toEqual(["Role p1 without hours", "Role p2 without hours (via group oncall)"]);
  });
});

describe("applyChanges", () => {
  const assign: AccessChange = { type: "assign", key: "new", profile_id: "p1", scope: "server:n1" };
  const unassign: AccessChange = { type: "unassign", key: "old", assignment: assignment("a2", "p1"), after: "new" };

  it("keeps the old assignment when the one that replaces it is refused", async () => {
    const ran: string[] = [];
    const run = (refuse: string) => (c: AccessChange) => {
      ran.push(c.key);
      return c.key === refuse ? Promise.reject(new Error("no")) : Promise.resolve();
    };
    expect((await applyChanges([assign, unassign], run("new"))).map((r) => r.ok)).toEqual([false, false]);
    expect(ran).toEqual(["new"]);
    expect((await applyChanges([assign, unassign], run(""))).map((r) => r.ok)).toEqual([true, true]);
    // Applied on its own later, it is an ordinary removal.
    expect((await applyChanges([unassign], run(""))).map((r) => r.ok)).toEqual([true]);
  });
});
