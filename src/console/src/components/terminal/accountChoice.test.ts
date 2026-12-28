import { describe, expect, it } from "vitest";

import type { MyNodeAccess, NodeAccess } from "../../api/loginGrants";
import { accountChoice, blockedText } from "./accountChoice";

const known = { saved: ["deploy"], discovered: ["root", "deploy", "backup"], recent: ["shop", "root"] };
const granted = (p: Partial<NodeAccess> = {}): MyNodeAccess => ({
  enforced: true,
  node: { accounts: ["backup", "deploy"], default_account: "deploy", commands: [], shell: true, ssh_tunnel: false, ...p },
});

describe("accountChoice without enforced grants", () => {
  it("offers saved, reported and recent accounts once, in that order", () => {
    const c = accountChoice({ enforced: false, node: null }, known);
    expect(c).toMatchObject({ limited: false, blocked: null, preselect: "deploy" });
    expect(c.options).toEqual([
      { login: "deploy", source: "saved" },
      { login: "root", source: "on node · recent" },
      { login: "backup", source: "on node" },
      { login: "shop", source: "recent" },
    ]);
  });

  it("ignores what grants would leave while they only report", () => {
    const c = accountChoice({ ...granted({ accounts: [], shell: false }), enforced: false }, known);
    expect(c.blocked).toBeNull();
    expect(c.options).toHaveLength(4);
  });

  it("starts on the last account where the node knows it, and copes with no answer", () => {
    expect(accountChoice(undefined, known, "backup").preselect).toBe("backup");
    expect(accountChoice(undefined, known, "nobody").preselect).toBe("deploy");
    expect(accountChoice(undefined, { saved: [], discovered: [], recent: [] }).preselect).toBeNull();
  });
});

describe("accountChoice with enforced grants", () => {
  it("offers only the granted accounts and starts on the default", () => {
    const c = accountChoice(granted(), { ...known, recent: ["deploy", "root"] }, "backup");
    expect(c).toMatchObject({ limited: true, blocked: null, preselect: "deploy" });
    expect(c.options).toEqual([
      { login: "backup", source: "granted" },
      { login: "deploy", source: "default · recent" },
    ]);
  });

  it("without a default starts on the last account, but only a granted one", () => {
    expect(accountChoice(granted({ default_account: null }), known, "deploy").preselect).toBe("deploy");
    expect(accountChoice(granted({ default_account: null }), known, "root").preselect).toBe("backup");
    expect(accountChoice(granted({ default_account: "gone" }), known).preselect).toBe("backup");
  });

  it("says why there is no terminal", () => {
    expect(accountChoice({ enforced: true, node: null }, known).blocked).toBe("no_access");
    expect(accountChoice(granted({ accounts: [], shell: false }), known).blocked).toBe("no_grant");
    expect(accountChoice(granted({ accounts: [], shell: false, ssh_tunnel: true }), known).blocked).toBe("tunnel_only");
    const c = accountChoice(granted({ shell: false, commands: ["docker ps"] }), known);
    expect(c.blocked).toBe("no_shell");
    expect(c.options).toEqual([]);
  });

  it("names the node and who can help", () => {
    expect(blockedText("no_grant", "lab-a")).toContain("login grant for lab-a");
    expect(blockedText("no_grant", "lab-a")).toContain("admin");
  });
});
