import { describe, expect, it } from "vitest";

import type { RoleBinding } from "../../api/types";
import { bindingsOf, builtinAt } from "./builtin";

const b = (id: string, user: string, role: RoleBinding["role"], kind: string, scope: string): RoleBinding => ({ id, user_id: user, role, scope: { kind, id: scope }, created_at: 0 });

const BINDINGS = [
  b("1", "u1", "operator", "project", "shop"),
  b("2", "u1", "auditor", "platform", "root"),
  b("3", "u1", "developer", "tenant", "t1"),
  b("4", "u2", "developer", "project", "shop"),
  b("5", "u1", "dba", "workspace", "w"),
];
const label = (k: string) => k.split(":")[1] ?? k;

describe("builtinAt", () => {
  it("shows an Operator on project shop on the project row, direct first", () => {
    const held = builtinAt(BINDINGS, "u1", "project:shop", ["workspace:w"], label);
    expect(held.map((h) => [h.binding.id, h.direct, h.via])).toEqual([
      ["1", true, ""],
      ["5", false, "from w"],
      ["2", false, "platform-wide"],
    ]);
  });

  it("inherits the project binding on its environments, never another user's", () => {
    const held = builtinAt(BINDINGS, "u1", "environment:prod", ["project:shop", "workspace:w"], label);
    expect(held.map((h) => [h.binding.id, h.direct])).toEqual([
      ["1", false],
      ["5", false],
      ["2", false],
    ]);
    expect(builtinAt(BINDINGS, "u2", "environment:prod", ["project:shop"], label).map((h) => h.binding.id)).toEqual(["4"]);
  });

  it("does not place a tenant binding on a row, and survives missing data", () => {
    expect(builtinAt(BINDINGS, "u1", "cluster:c", ["workspace:w"], label).map((h) => h.binding.id)).toEqual(["5", "2"]);
    expect(builtinAt(undefined, "u1", "project:shop", [], label)).toEqual([]);
    expect(bindingsOf([null as unknown as RoleBinding, { id: "x", user_id: "u1" } as RoleBinding], "u1")).toEqual([]);
  });
});
