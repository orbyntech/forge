import { describe, expect, it } from "vitest";

import type { MyNodeAccess, NodeAccess } from "../../api/loginGrants";
import { accountChoice, blockedText, closedElsewhere, closedText, endsAtText } from "./accountChoice";

const known = { saved: ["deploy"], discovered: ["root", "deploy", "backup"], recent: ["shop", "root"] };
const granted = (p: Partial<NodeAccess> = {}): MyNodeAccess => ({
  enforced: true,
  node: { name: "lab-a", accounts: ["backup", "deploy"], default_account: "deploy", commands: [], shell: true, ssh_tunnel: false, ends_at: null, closed: null, ...p },
});

describe("a closed access window", () => {
  const closed = "the access window `Night` is open 00:00–03:00 every day (Europe/Amsterdam). It opens next on Tue 5 Jan 2027 at 00:00.";

  it("blocks the node, also while login grants only report", () => {
    for (const enforced of [true, false]) {
      expect(accountChoice({ ...granted({ closed }), enforced }, known)).toEqual({ limited: true, options: [], preselect: null, blocked: "closed" });
    }
  });

  it("shows the server's text as a sentence", () => {
    expect(blockedText("closed", "lab-a", closed)).toBe('You have no access to lab-a at this hour. The access window "Night" is open 00:00–03:00 every day (Europe/Amsterdam). It opens next on Tue 5 Jan 2027 at 00:00.');
    expect(blockedText("closed", "lab-a")).toBe("You have no access to lab-a at this hour.");
    expect(closedText("it is closed")).toBe("It is closed.");
  });
});

describe("closedElsewhere", () => {
  it("names closed nodes that no other list has, by name", () => {
    const row = (name: string, closed: string | null) => ({ ...granted({ name, closed }).node! });
    const mine = new Map([["n1", row("lab-c", "opens later")], ["n2", row("lab-b", "opens later")], ["n3", row("lab-a", "opens later")], ["n4", row("lab-d", null)]]);
    expect(closedElsewhere(mine, [{ id: "n3" }])).toEqual([{ id: "n2", name: "lab-b", why: "Opens later." }, { id: "n1", name: "lab-c", why: "Opens later." }]);
    expect(closedElsewhere(undefined, [])).toEqual([]);
  });
});

describe("endsAtText", () => {
  it("names the day only when it is another one", () => {
    const now = new Date(2027, 0, 4, 22, 0).getTime();
    expect(endsAtText(now + 3_600_000, now)).toMatch(/^at .*(23|11)/);
    expect(endsAtText(now + 5 * 3_600_000, now)).toMatch(/^on .*2027/);
  });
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
