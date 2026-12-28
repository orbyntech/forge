import { describe, expect, it } from "vitest";

import { normRules, normVerdict } from "../../api/remoteRules";
import { type RuleForm, accountsText, emptyRuleForm, formOf, isKnown, matchText, programProblem, ruleBody, ruleProblem, splitPrograms, timesOf, tryBody, tryProblem, verdictText } from "./rules";

const rule = (o: object = {}) => normRules([{ id: "r1", name: "Restart", enabled: true, scope: { kind: "workspace", id: "w1", name: "lab" }, matches: { kind: "program", names: ["systemctl"], arguments: "restart" }, result: "approve", approvers: 2, ...o }])[0]!;
const form = (o: Partial<RuleForm> = {}): RuleForm => ({ ...emptyRuleForm("workspace:w1"), name: "Restart", programs: ["systemctl"], ...o });

describe("a rule in words", () => {
  it("says what it matches", () => {
    expect(matchText({ kind: "program", names: ["rm", "dd"] })).toBe("rm, dd");
    expect(matchText({ kind: "exact", command: "sh -c x" })).toBe("sh -c x");
    expect(matchText(null)).toBe("Not known to this console");
  });

  it("says for which accounts", () => {
    expect(accountsText(rule())).toBe("Every account");
    expect(accountsText(rule({ accounts: ["root", "postgres"] }))).toBe("root, postgres");
    expect(accountsText(rule({ privileged_accounts: true }))).toBe("Root and its equals");
  });

  it("does not let a rule it only half knows be changed", () => {
    expect(isKnown(rule())).toBe(true);
    expect(isKnown(rule({ result: "ask_twice" }))).toBe(false);
    expect(isKnown(rule({ matches: { kind: "moon" } }))).toBe(false);
  });
});

describe("the form", () => {
  it("saves a rule that is there unchanged", () => {
    const hours = { days: ["fri", "sat"], start: "18:00", end: "08:00", zone: "Europe/Berlin" };
    const r = rule({ hours, protected_only: true, who: [{ kind: "group", id: "g1", name: "ops" }, { kind: "user", id: "u1", name: "ada" }], accounts: ["root"], approver_group: { kind: "group", id: "g2", name: "dba" }, keep_output: true });
    expect(ruleBody(formOf(r))).toEqual({
      name: "Restart",
      enabled: true,
      scope: "workspace:w1",
      protected_only: true,
      users: ["u1"],
      groups: ["g1"],
      accounts: ["root"],
      privileged_accounts: false,
      hours,
      matches: { kind: "program", names: ["systemctl"], arguments: "restart" },
      result: "approve",
      approvers: 2,
      approver_group: "g2",
      keep_output: true,
    });
  });

  it("keeps no output unless the rule says so", () => {
    expect(ruleBody(formOf(rule()))).not.toHaveProperty("keep_output");
    expect(ruleBody({ ...formOf(rule({ keep_output: true })), enabled: false }).keep_output).toBe(true);
  });

  it("sends only what belongs to the chosen kind and result", () => {
    const b = ruleBody(form({ match: "shell", result: "reason", pattern: "x", command: "y", approverGroup: "g2", accounts: ["root"] }));
    expect(b.matches).toEqual({ kind: "shell" });
    expect(b).not.toHaveProperty("approvers");
    expect(b).not.toHaveProperty("approver_group");
    expect(b).not.toHaveProperty("hours");
    expect(b.accounts).toEqual([]);
  });

  it("keeps the spaces of an exact command", () => {
    expect(ruleBody(form({ match: "exact", command: " a  b" })).matches).toEqual({ kind: "exact", command: " a  b" });
  });

  it("names the first problem", () => {
    expect(ruleProblem(form())).toBeNull();
    expect(ruleProblem(form({ name: " " }))).toBe("Name the rule");
    expect(ruleProblem(form({ programs: [] }))).toBe("Name a program");
    expect(ruleProblem(form({ match: "exact" }))).toBe("Enter the command line");
    expect(ruleProblem(form({ match: "unknown", result: "allow" }))).toMatch(/cannot allow/);
    expect(ruleProblem(form({ match: "unknown" }))).toBeNull();
    expect(ruleProblem(form({ scope: "" }))).toBe("Choose where it holds");
    expect(ruleProblem(form({ about: "named" }))).toBe("Name an account");
    expect(ruleProblem(form({ timed: true, hours: { ...form().hours, days: [] } }))).not.toBeNull();
    expect(ruleProblem(form({ pattern: "é".repeat(251) }))).toMatch(/too long/);
  });

  it("takes program names, not paths", () => {
    expect(splitPrograms("rm, dd\nmkfs.ext4 ")).toEqual(["rm", "dd", "mkfs.ext4"]);
    expect(programProblem("mkfs.ext4")).toBeNull();
    expect(programProblem("/usr/bin/rm")).toMatch(/without its folder/);
    expect(programProblem("x".repeat(65))).not.toBeNull();
  });
});

describe("trying a command", () => {
  const f = { server: "n1", account: " deploy ", user: "", what: "command", command: "uptime", container: false, allRules: false } as const;

  it("needs a node, an account and a command", () => {
    expect(tryProblem(f)).toBeNull();
    expect(tryProblem({ ...f, server: "" })).toBe("Choose a node");
    expect(tryProblem({ ...f, account: " " })).toBe("Name the account");
    expect(tryProblem({ ...f, account: "", container: true })).toBeNull();
    expect(tryProblem({ ...f, command: "" })).toBe("Enter a command");
    expect(tryProblem({ ...f, command: "", what: "shell" })).toBeNull();
  });

  it("sends a command or a shell, never both", () => {
    expect(tryBody(f)).toEqual({ server_id: "n1", account: "deploy", command: "uptime" });
    expect(tryBody({ ...f, what: "shell", container: true, allRules: true, user: "u1" })).toEqual({ server_id: "n1", account: "", user: "u1", shell: true, container: true, all_rules: true });
  });

  it("says what would happen", () => {
    expect(verdictText(normVerdict({ result: "allow" }))).toBe("No rule matches, so it would start at once.");
    expect(verdictText(normVerdict({ result: "approve", approvers: 2, reason_required: true }))).toBe("It would wait for 2 other people to approve it. A reason is needed too.");
    expect(verdictText(normVerdict({ result: "new" }))).toMatch(/does not know/);
  });
});

describe("times", () => {
  it("takes whole minutes in the server's limits", () => {
    expect(timesOf("60", " 30 ")).toEqual({ answer_minutes: 60, use_minutes: 30 });
    for (const [a, u] of [["0", "30"], ["1441", "30"], ["1.5", "30"], ["60", "241"], ["60", ""]] as const) expect(typeof timesOf(a, u)).toBe("string");
  });
});
