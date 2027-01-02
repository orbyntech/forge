import { describe, expect, it } from "vitest";

import { normDirectLogins } from "../../api/directLogins";
import { DIRECT, directState, waysText } from "./directLogins";

const node = { kind: "server", id: "n1", name: "lab-a" };

describe("logins without Forge", () => {
  it("never reads a node that does not say as one without such accounts", () => {
    const states = [{ node, accounts: null }, { node }, { node, accounts: "x" }, { node, accounts: [] }, { node, accounts: [{ name: "root", keys: 1 }] }].map((x) => directState(normDirectLogins([x])[0]!));
    expect(states).toEqual(["unknown", "unknown", "unknown", "none", "open"]);
    expect(DIRECT.unknown.label).toBe("Not known");
  });

  it("survives a partial answer", () => {
    expect(normDirectLogins(null)).toEqual([]);
    expect(normDirectLogins([null, { accounts: [] }])).toEqual([]);
    expect(normDirectLogins([{ node, accounts: [null] }])[0]?.accounts).toEqual([{ name: "—", keys: null, password: false }]);
  });

  it("says how an account can log in", () => {
    expect(waysText({ name: "root", keys: 2, password: true })).toBe("2 keys, password");
    expect(waysText({ name: "root", keys: 1, password: false })).toBe("1 key");
    expect(waysText({ name: "root", keys: 0, password: true })).toBe("password");
    expect(waysText({ name: "root", keys: null, password: false })).toBe("how is not known");
  });
});
