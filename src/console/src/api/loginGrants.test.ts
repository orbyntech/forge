import { describe, expect, it } from "vitest";

import { normLoginGrants, normLoginPolicy, normMyAccess } from "./loginGrants";

describe("normLoginGrants", () => {
  it("fills in every missing field and drops rows without an id", () => {
    expect(normLoginGrants([{ id: "g1" }, {}, null])).toEqual([
      {
        id: "g1",
        grantee: { kind: "", id: "", name: "—" },
        scope: { kind: "", id: "", name: "—" },
        accounts: [],
        any_account: false,
        default_account: null,
        commands: [],
        ssh_tunnel: false,
        expires_at: null,
        expired: false,
        created_by: "",
        created_at: null,
      },
    ]);
    expect(normLoginGrants({ error: "x" })).toEqual([]);
  });
});

describe("normLoginPolicy", () => {
  it("knows both modes and nothing else", () => {
    expect(normLoginPolicy({ mode: "report" })).toEqual({ mode: "report", findings: [] });
    expect(normLoginPolicy({ mode: "enforce", findings: null }).mode).toBe("enforce");
    expect(normLoginPolicy({ mode: "audit" }).mode).toBeNull();
    expect(normLoginPolicy(null)).toEqual({ mode: null, findings: [] });
  });

  it("reads a finding with missing parts", () => {
    expect(normLoginPolicy({ mode: "report", findings: [{ account: "deploy" }] }).findings[0]).toMatchObject({ account: "deploy", reason: "", count: 1, last_at: null, node: { name: "—" } });
  });
});

describe("normMyAccess", () => {
  it("picks the node that was asked for", () => {
    const raw = { enforced: true, nodes: [{ node: { id: "n2" }, accounts: ["root"] }, { node: { id: "n1" }, accounts: ["deploy", 3], shell: false, commands: ["docker ps"] }] };
    expect(normMyAccess(raw, "n1")).toEqual({ enforced: true, node: { accounts: ["deploy"], default_account: null, commands: ["docker ps"], shell: false, ssh_tunnel: false } });
  });

  it("without the node or an answer nothing is granted, and nothing enforced", () => {
    expect(normMyAccess({ enforced: true, nodes: [] }, "n1")).toEqual({ enforced: true, node: null });
    expect(normMyAccess({}, "n1")).toEqual({ enforced: false, node: null });
  });
});
