import { describe, expect, it } from "vitest";

import { APPROVAL_NEEDED, BREAK_GLASS_USED, SESSION_UNRECORDED, TERMINAL_COMMAND, TERMINAL_OPEN, type TerminalSpec } from "../../api/alerts";
import { type TerminalForm, conditionsFor, terminalFields, terminalRuleText, terminalSummary, toTerminalSpec, valueText } from "./terminalRule";

const spec: TerminalSpec = {
  conditions: [
    { field: "command", op: "matches", pattern: "(?i)\\bdrop\\s+table\\b" },
    { field: "login", op: "not_matches", pattern: "^root$" },
  ],
  include_started: true,
  show_command: true,
  quiet_minutes: 45,
};
const form = (p: Partial<TerminalForm> = {}): TerminalForm => ({ ...terminalFields(spec), ...p });

describe("terminal rule spec", () => {
  it("saves an existing spec unchanged", () => {
    expect(toTerminalSpec(TERMINAL_COMMAND, terminalFields(spec))).toEqual(spec);
  });

  it("defaults what a spec leaves out", () => {
    const defaults = { conditions: [], includeStarted: false, showCommand: false, quiet: "15" };
    expect(terminalFields(undefined)).toEqual(defaults);
    expect(terminalFields({ conditions: [null, { field: "nonsense", pattern: "x" }] })).toEqual(defaults);
    expect(toTerminalSpec(TERMINAL_OPEN, terminalFields({}))).toMatchObject({ conditions: [], quiet_minutes: 15 });
  });

  it("keeps the spaces of a pattern", () => {
    const out = toTerminalSpec(TERMINAL_COMMAND, form({ conditions: [{ field: "command", op: "matches", pattern: "rm " }] }));
    expect(out).toMatchObject({ conditions: [{ pattern: "rm " }] });
  });
});

describe("terminal rule validation", () => {
  it("needs a condition on the command, for command rules only", () => {
    const conditions: TerminalForm["conditions"] = [{ field: "person", op: "matches", pattern: "ann" }];
    expect(toTerminalSpec(TERMINAL_COMMAND, form({ conditions }))).toMatch(/condition on the command/);
    expect(typeof toTerminalSpec(TERMINAL_OPEN, form({ conditions }))).toBe("object");
  });

  it("refuses a command or its account in a rule about opening a terminal", () => {
    for (const field of ["command", "account"] as const) expect(toTerminalSpec(TERMINAL_OPEN, form({ conditions: [{ field, op: "matches", pattern: "x" }] }))).toMatch(/cannot look at commands/);
  });

  it("limits the patterns and their number", () => {
    const row = (pattern: string) => ({ field: "command", op: "matches", pattern }) as const;
    expect(toTerminalSpec(TERMINAL_COMMAND, form({ conditions: [row("")] }))).toMatch(/Fill in/);
    expect(typeof toTerminalSpec(TERMINAL_COMMAND, form({ conditions: [row("x".repeat(500))] }))).toBe("object");
    expect(toTerminalSpec(TERMINAL_COMMAND, form({ conditions: [row("x".repeat(501))] }))).toMatch(/500 characters/);
    expect(typeof toTerminalSpec(TERMINAL_COMMAND, form({ conditions: Array.from({ length: 20 }, () => row("x")) }))).toBe("object");
    expect(toTerminalSpec(TERMINAL_COMMAND, form({ conditions: Array.from({ length: 21 }, () => row("x")) }))).toMatch(/at most 20/);
  });

  it("takes 1 to 1440 whole quiet minutes", () => {
    for (const quiet of ["", "0", "1.5", "1441", "x"]) expect(toTerminalSpec(TERMINAL_COMMAND, form({ quiet }))).toMatch(/quiet time/);
    for (const quiet of ["1", "1440"]) expect(toTerminalSpec(TERMINAL_COMMAND, form({ quiet }))).toMatchObject({ quiet_minutes: Number(quiet) });
  });
});

describe("terminal rule subject and words", () => {
  it("drops command rows for opening a terminal, and starts a command rule with one", () => {
    expect(conditionsFor(TERMINAL_OPEN, spec.conditions).map((c) => c.field)).toEqual(["login"]);
    expect(conditionsFor(TERMINAL_COMMAND, [spec.conditions[1]!]).map((c) => c.field)).toEqual(["command", "login"]);
    expect(conditionsFor(TERMINAL_COMMAND, spec.conditions)).toEqual(spec.conditions);
  });

  it("says the condition in words, and leaves measured rules alone", () => {
    expect(terminalRuleText({ subject: TERMINAL_COMMAND, spec })).toBe("When command matches (?i)\\bdrop\\s+table\\b and login does not match ^root$");
    expect(terminalRuleText({ subject: TERMINAL_OPEN, spec: {} })).toBe("Any terminal");
    expect(terminalRuleText({ subject: "node.cpu.percent", spec: {} })).toBeUndefined();
    expect(terminalSummary(TERMINAL_OPEN, terminalFields({}), "any node")).toBe("Fires when somebody opens a terminal on any node; resolves when the terminal ends.");
  });

  it("reads the value of a timeline event", () => {
    expect(valueText({ type: "state", value: "ann (root) on lab-a: rm -rf /srv" })).toBe("ann (root) on lab-a: rm -rf /srv");
    expect(valueText(undefined)).toBeUndefined();
    expect(valueText({ type: "state", value: { a: 1 } })).toBeUndefined();
  });
});

describe("rules about approvals and break-glass", () => {
  it("have no conditions, whatever was chosen before", () => {
    for (const subject of [APPROVAL_NEEDED, BREAK_GLASS_USED]) {
      expect(conditionsFor(subject, spec.conditions)).toEqual([]);
      expect(toTerminalSpec(subject, form({ quiet: "x" }))).toEqual({ conditions: [], include_started: false, show_command: false, quiet_minutes: 15 });
    }
  });

  it("keep the minutes of a session that is not recorded, which ends by itself", () => {
    expect(conditionsFor(SESSION_UNRECORDED, spec.conditions)).toEqual([]);
    expect(toTerminalSpec(SESSION_UNRECORDED, form({ quiet: "60" }))).toEqual({ conditions: [], include_started: false, show_command: false, quiet_minutes: 60 });
    expect(toTerminalSpec(SESSION_UNRECORDED, form({ quiet: "0" }))).toMatch(/quiet time/);
    expect(terminalRuleText({ subject: SESSION_UNRECORDED, spec: {} })).toBe("A shell that should be recorded is not");
    expect(terminalSummary(SESSION_UNRECORDED, terminalFields({}), "any node")).toBe("Fires when a shell on any node should be recorded and is not; resolves after 15 minutes.");
  });

  it("say who ends the alarm", () => {
    expect(terminalRuleText({ subject: APPROVAL_NEEDED, spec: {} })).toBe("Until somebody decides");
    expect(terminalSummary(BREAK_GLASS_USED, form(), "any node")).toBe("Fires when somebody uses break-glass on any node; resolves when somebody else reviews it.");
  });
});
