import { describe, expect, it } from "vitest";

import { normBreakGlass, normRequest } from "./remoteRequests";
import { normRules, normVerdict } from "./remoteRules";

describe("rules from the server", () => {
  it("defaults what is missing and drops rows without an id", () => {
    const [r, ...rest] = normRules([{ id: "r1" }, { name: "no id" }, null]);
    expect(rest).toEqual([]);
    expect(r).toMatchObject({ name: "—", enabled: false, matches: null, result: null, who: [], accounts: [], hours: null, approvers: 0, approver_group: null });
    expect(normRules({ error: "x" })).toEqual([]);
  });

  it("does not guess a kind or result it does not know", () => {
    const [r] = normRules([{ id: "r1", matches: { kind: "moon" }, result: "ask_twice" }]);
    expect([r?.matches, r?.result]).toEqual([null, null]);
  });

  it("reads hours and arguments", () => {
    const [r] = normRules([{ id: "r1", matches: { kind: "program", names: ["rm", 3], arguments: "-rf" }, hours: { days: ["fri", "x"], start: "18:00", end: "08:00", zone: "UTC" } }]);
    expect(r?.matches).toEqual({ kind: "program", names: ["rm"], arguments: "-rf" });
    expect(r?.hours).toEqual({ days: ["fri"], start: "18:00", end: "08:00", zone: "UTC" });
  });

  it("reads a verdict without its parts", () => {
    expect(normVerdict(undefined)).toEqual({ result: null, matched: [], approvers: 0, reason_required: false, unknown: "", programs: [] });
  });
});

describe("requests from the server", () => {
  it("defaults what is missing", () => {
    expect(normRequest({})).toBeNull();
    expect(normRequest({ id: "q1" })).toMatchObject({ node: null, command: null, minutes: null, needs: [], decisions: [], yours: false, expires_at: null, stdin_bytes: 0 });
  });

  it("tells an empty command from none", () => {
    expect(normRequest({ id: "q1", command: "" })?.command).toBe("");
  });

  it("drops break-glass rows that cannot be reviewed", () => {
    expect(normBreakGlass([{ session: "s1" }, { reason: "x" }])).toHaveLength(1);
    expect(normBreakGlass([{ session: "s1" }])[0]).toMatchObject({ reviewed_by: null, reason: "", at: null });
  });
});
