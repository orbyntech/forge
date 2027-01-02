import { describe, expect, it } from "vitest";

import { describePrincipal, principalLists, principalNameMap, principalRef } from "./principals";

const ADA = "01a29de8-fa0e-4c3b-9d1e-2f3a4b5c6d7e";
const CI = "7f000000-0000-4000-8000-000000000001";
const names = new Map([
  [ADA, "Ada Lovelace"],
  [CI, "ci-deployer"],
]);

describe("principalRef", () => {
  it("keeps a string and joins `{ type, id }` without shortening the id", () => {
    expect(principalRef(`user:${ADA}`)).toBe(`user:${ADA}`);
    expect(principalRef({ type: "user", id: ADA })).toBe(`user:${ADA}`);
    expect(principalRef({ id: ADA })).toBe(ADA);
  });

  it("is empty for anything else", () => {
    for (const v of [undefined, null, 42, {}, { type: 1, id: 2 }]) expect(principalRef(v)).toBe("");
  });
});

describe("describePrincipal", () => {
  it("names users and service accounts from the map, in either wire shape", () => {
    expect(describePrincipal(`user:${ADA}`, names)).toEqual({ kind: "user", name: "Ada Lovelace", ref: `user:${ADA}` });
    expect(describePrincipal({ type: "user", id: CI }, names).name).toBe("ci-deployer");
    expect(describePrincipal(ADA, names)).toEqual({ kind: "user", name: "Ada Lovelace", ref: `user:${ADA}` });
  });

  it("falls back to the short id for a user it cannot name", () => {
    const p = describePrincipal("user:deadbeef-0000-4000-8000-000000000000", new Map());
    expect(p.name).toBe("…00000000");
    expect(p.ref).toBe("user:deadbeef-0000-4000-8000-000000000000");
  });

  it("names Forge's own tasks", () => {
    expect(describePrincipal("system:forge", names).name).toBe("Forge");
    expect(describePrincipal("system:tag-watch", names).name).toBe("tag watch");
    expect(describePrincipal({ type: "system", id: "reconciler" }, names)).toMatchObject({ kind: "system", name: "reconciler" });
    expect(describePrincipal("system:some-new-task", names).name).toBe("some new task");
  });

  it("shortens agents, tokens and unknown kinds", () => {
    expect(describePrincipal(`agent:${ADA}`, names).name).toBe("agent …4b5c6d7e");
    expect(describePrincipal(`grant:${ADA}`, names)).toMatchObject({ kind: "other", name: "grant …4b5c6d7e" });
  });

  it("shows a dash for no principal", () => {
    expect(describePrincipal(undefined, names)).toEqual({ kind: "none", name: "—", ref: "" });
    expect(describePrincipal("", names).name).toBe("—");
  });
});

describe("principalNameMap", () => {
  it("prefers a user's display name, then login, and adds service accounts", () => {
    const m = principalNameMap(
      [
        { id: ADA, display_name: "", username: "ada" },
        { id: "u2", display_name: "Grace", username: "grace" },
        { nope: true },
      ],
      [{ id: CI, name: "ci-deployer" }, null],
    );
    expect(m.get(ADA)).toBe("ada");
    expect(m.get("u2")).toBe("Grace");
    expect(m.get(CI)).toBe("ci-deployer");
  });

  it("is empty when the lists are missing or malformed", () => {
    expect(principalNameMap(undefined, { error: "forbidden" }).size).toBe(0);
  });
});

describe("principalLists", () => {
  it("lists users with user.manage, which covers service accounts too", () => {
    expect(principalLists({ users_manage: true, access_manage: true })).toEqual({ users: true, accounts: false });
  });

  it("lists service accounts only with access.manage", () => {
    expect(principalLists({ users_manage: false, access_manage: true })).toEqual({ users: false, accounts: true });
  });

  it("fetches nothing for other viewers, fleet view included, or before the capabilities arrive", () => {
    expect(principalLists({ users_manage: false, access_manage: false, fleet_view: true } as { users_manage: boolean; access_manage: boolean })).toEqual({ users: false, accounts: false });
    expect(principalLists(undefined)).toEqual({ users: false, accounts: false });
  });
});
