import { describe, expect, it } from "vitest";

import { commandLogParams, normCommand, normSession, parseCommandLogSearch } from "./commandLog";

describe("command log search", () => {
  it("defaults to a day, and to all time for one terminal", () => {
    expect(parseCommandLogSearch({}).range).toBe("24h");
    expect(parseCommandLogSearch({ session: "s1" }).range).toBe("all");
    expect(parseCommandLogSearch({ since: 5 })).toMatchObject({ range: undefined, since: 5 });
    expect(parseCommandLogSearch({ kind: "nonsense", range: "nonsense" })).toMatchObject({ kind: undefined, range: "24h" });
  });

  it("sends the filters under the server's names", () => {
    const f = { q: " rm ", person: "u1", node: "n1", env: "e1", kind: "exec", session: "s1", started: true, range: "1h" } as const;
    const p = new URLSearchParams(commandLogParams("commands", f, "9:c1", 3_600_005));
    expect(Object.fromEntries(p)).toEqual({ limit: "100", since: "5", user: "u1", server: "n1", environment: "e1", kind: "exec", session: "s1", q: "rm", started: "true", before: "9:c1" });
    const s = new URLSearchParams(commandLogParams("sessions", f));
    expect([s.has("q"), s.has("started")]).toEqual([false, false]);
  });
});

describe("command log rows", () => {
  it("defaults every missing field", () => {
    expect(normCommand(null)).toMatchObject({ command: "", typed: true, truncated: false, skipped: 0, session: { recorded: false, environments: [] } });
    expect(normSession({ environments: [null, { id: "e1", name: "prod" }], kind: "new" })).toMatchObject({ kind: "terminal", environments: [{ id: "e1", name: "prod" }], ended_at: null, container: null });
  });
});
