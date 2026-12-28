import { describe, expect, it } from "vitest";

import type { LoginFinding } from "../../api/loginGrants";
import { type GrantForm, accountProblem, emptyGrantForm, formBody, formForFinding, formProblem, kindsOfLogin, reasonText, splitAccounts } from "./loginGrants";

const NOW = new Date("2026-01-10T12:00:00").getTime();
const form = (p: Partial<GrantForm> = {}): GrantForm => ({ ...emptyGrantForm(), user: "u1", scope: "server:n1", accounts: ["deploy"], ...p });
const finding = (p: Partial<LoginFinding> = {}): LoginFinding => ({
  user: { kind: "user", id: "u1", name: "ada" },
  node: { kind: "server", id: "n1", name: "lab-a" },
  account: "deploy",
  reason: "account_not_granted",
  count: 2,
  last_at: NOW,
  ...p,
});

describe("reasonText", () => {
  it("says every reason the server sends in words", () => {
    for (const r of ["account_not_granted", "privileged_account", "account_unknown", "command_not_listed", "no_shell", "no_ssh_tunnel"]) {
      expect(reasonText(r)).not.toContain("_");
      expect(reasonText(r)).not.toBe(r.replace(/_/g, " "));
    }
  });

  it("still reads for a reason it does not know, or none", () => {
    expect(reasonText("outside_window")).toBe("outside window");
    expect(reasonText("")).toBe("—");
  });
});

describe("kindsOfLogin", () => {
  it("counts, and says when the server's list is full", () => {
    expect(kindsOfLogin([])).toBe("0 kinds of login");
    expect(kindsOfLogin([finding()])).toBe("1 kind of login");
    expect(kindsOfLogin(Array.from({ length: 500 }, () => finding()))).toBe("at least 500 kinds of login");
  });
});

describe("formProblem", () => {
  it("accepts a person, a place and an account", () => {
    expect(formProblem(form(), NOW)).toBeNull();
  });

  it("names the first thing that is missing", () => {
    expect(formProblem(emptyGrantForm(), NOW)).toBe("Choose a person");
    expect(formProblem(form({ who: "group" }), NOW)).toBe("Choose a group");
    expect(formProblem(form({ scope: "" }), NOW)).toBe("Choose where it applies");
    expect(formProblem(form({ accounts: [] }), NOW)).toBe("Add an account");
    expect(formProblem(form({ onlyCommands: true, commands: " \n" }), NOW)).toBe("List a command");
  });

  it("needs no account for tunnels only, or with any ordinary account", () => {
    expect(formProblem(form({ accounts: [], sshTunnel: true }), NOW)).toBeNull();
    expect(formProblem(form({ accounts: [], anyAccount: true }), NOW)).toBeNull();
  });

  it("wants a default that the grant covers", () => {
    expect(formProblem(form({ defaultAccount: "backup" }), NOW)).toBe("The default must be one of the accounts");
    expect(formProblem(form({ defaultAccount: "backup", anyAccount: true }), NOW)).toBeNull();
    expect(formProblem(form({ defaultAccount: "a b", anyAccount: true }), NOW)).toBe("The default account is not an account name");
  });

  it("checks a custom date", () => {
    expect(formProblem(form({ expiry: "custom" }), NOW)).toBe("Choose a date");
    expect(formProblem(form({ expiry: "custom", until: "2026-01-10T11:00" }), NOW)).toBe("The date must be within the next year");
    expect(formProblem(form({ expiry: "custom", until: "2028-01-10T11:00" }), NOW)).toBe("The date must be within the next year");
    expect(formProblem(form({ expiry: "custom", until: "2026-01-10T13:00" }), NOW)).toBeNull();
  });
});

describe("formBody", () => {
  it("sends only what was filled in", () => {
    expect(formBody(form(), NOW)).toEqual({ user: "u1", scope: "server:n1", accounts: ["deploy"], any_account: false, commands: [], ssh_tunnel: false });
  });

  it("sends the group and not a person picked before", () => {
    const b = formBody(form({ who: "group", group: "g1" }), NOW);
    expect(b.group).toBe("g1");
    expect(b).not.toHaveProperty("user");
  });

  it("sends each command once and as typed, and never a tunnel beside them", () => {
    const b = formBody(form({ onlyCommands: true, sshTunnel: true, commands: "docker ps\n\n  systemctl restart  shop \ndocker ps" }), NOW);
    expect(b.commands).toEqual(["docker ps", "systemctl restart  shop"]);
    expect(b.ssh_tunnel).toBe(false);
  });

  it("leaves out commands typed before the limit was turned off", () => {
    expect(formBody(form({ commands: "docker ps" }), NOW).commands).toEqual([]);
  });

  it("turns the expiry into minutes", () => {
    expect(formBody(form({ expiry: "8h" }), NOW).expires_in_minutes).toBe(480);
    expect(formBody(form({ expiry: "30d" }), NOW).expires_in_minutes).toBe(43_200);
    expect(formBody(form({ expiry: "custom", until: "2026-01-10T13:30" }), NOW).expires_in_minutes).toBe(90);
  });
});

describe("formForFinding", () => {
  it("covers the login that was seen", () => {
    const f = formForFinding(finding());
    expect(formProblem(f, NOW)).toBeNull();
    expect(formBody(f, NOW)).toMatchObject({ user: "u1", scope: "server:n1", accounts: ["deploy"], commands: [], ssh_tunnel: false });
  });

  it("allows the tunnel and no account for a tunnel", () => {
    expect(formForFinding(finding({ reason: "no_ssh_tunnel", account: "" }))).toMatchObject({ accounts: [], sshTunnel: true });
  });

  it("does not hand out a shell for a command that was not listed", () => {
    const f = formForFinding(finding({ reason: "command_not_listed" }));
    expect(f.onlyCommands).toBe(true);
    expect(formProblem(f, NOW)).toBe("List a command");
  });
});

describe("account names", () => {
  it("splits pasted lists and checks each name", () => {
    expect(splitAccounts(" deploy, shop\nbackup ")).toEqual(["deploy", "shop", "backup"]);
    expect(accountProblem("deploy")).toBeNull();
    expect(accountProblem("-rf")).not.toBeNull();
    expect(accountProblem("a".repeat(33))).not.toBeNull();
  });
});
