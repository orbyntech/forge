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
    const f = { q: " rm ", person: "u1", node: "n1", env: "e1", kind: "exec", session: "s1", started: true, failed: true, recording: true, range: "1h" } as const;
    const p = new URLSearchParams(commandLogParams("commands", f, "9:c1", 3_600_005));
    expect(Object.fromEntries(p)).toEqual({ limit: "100", since: "5", user: "u1", server: "n1", environment: "e1", kind: "exec", session: "s1", q: "rm", started: "true", before: "9:c1" });
    const s = new URLSearchParams(commandLogParams("sessions", f));
    expect([s.get("q"), s.get("failed"), s.get("recording"), s.has("started")]).toEqual(["rm", "true", "true", false]);
  });
});

describe("command log rows", () => {
  it("keeps an exit status that is not known apart from 0", () => {
    expect(normSession({ outcome: { reason: "exited", exit_status: 0 } }).outcome).toMatchObject({ exit_status: 0, bytes_in: 0, stdin_sha256: "" });
    expect(normSession({ outcome: { reason: "client_gone" } }).outcome).toMatchObject({ reason: "client_gone", exit_status: null });
    expect(normSession({ sent: { text: "ls" } }).sent).toEqual({ text: "ls", length: 0, sha256: "", truncated: false, tty: false });
  });

  it("tells a recording that runs or was cut from none", () => {
    expect(normSession({ recording: { bytes: 0, expires_at: 9 } }).recording).toEqual({ bytes: 0, cut: "", expires_at: 9 });
    expect(normSession({ recording: { bytes: 5, cut: "too_large" } }).recording).toEqual({ bytes: 5, cut: "too_large", expires_at: null });
  });

  it("defaults every missing field", () => {
    expect(normCommand(null)).toMatchObject({ command: "", typed: true, truncated: false, skipped: 0, session: { recorded: false, environments: [] } });
    expect(normSession({ environments: [null, { id: "e1", name: "prod" }], kind: "new" })).toMatchObject({ kind: "terminal", environments: [{ id: "e1", name: "prod" }], ended_at: null, container: null, source_ip: "", login_grant: "", approval: "", sent: null, outcome: null, recording: null });
  });
});
