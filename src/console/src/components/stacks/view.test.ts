import { describe, expect, it } from "vitest";

import type { Finding } from "../../api/stacks";
import { statusLine, topFindings } from "./view";

describe("statusLine", () => {
  const now = 1_000_000_000_000;

  it("computes uptime from the start time, never Docker's stale text", () => {
    expect(statusLine({ state: "running", exit_code: null, started_at: now - 3 * 3600_000 }, now)).toBe("up 3h 0m");
  });

  it("says nothing for a running container without a start time", () => {
    expect(statusLine({ state: "running", exit_code: null }, now)).toBe("");
  });

  it("shows the exit code of a stopped container", () => {
    expect(statusLine({ state: "exited", exit_code: 137 }, now)).toBe("exit 137");
    expect(statusLine({ state: "created", exit_code: null }, now)).toBe("");
  });
});

describe("topFindings", () => {
  const mesh: Finding = { service: "", severity: "info", message: "lab-a is not on the cluster network" };
  const top: Finding = { service: "", severity: "info", message: "stack-wide note" };

  it("drops top findings a node group already shows", () => {
    const preview = { findings: [mesh, top], nodes: [{ findings: [mesh] }] } as unknown as Parameters<typeof topFindings>[0];
    expect(topFindings(preview)).toEqual([top]);
  });

  it("tolerates a missing preview", () => {
    expect(topFindings(null)).toEqual([]);
  });
});
