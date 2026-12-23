import { describe, expect, it } from "vitest";

import type { JobStatus } from "./types";
import { runStatus } from "./workloads";

describe("runStatus", () => {
  const of = (...s: JobStatus[]) => s.map((status) => ({ status }));

  it("keeps the feed's value until the jobs load", () => {
    expect(runStatus([], "running")).toBe("running");
  });

  it("runs while a job is queued or running, then fails, aborts or succeeds", () => {
    expect(runStatus(of("succeeded", "queued"), "x")).toBe("running");
    expect(runStatus(of("failed", "running"), "x")).toBe("running");
    expect(runStatus(of("succeeded", "failed", "cancelled"), "x")).toBe("failed");
    expect(runStatus(of("succeeded", "cancelled"), "x")).toBe("aborted");
    expect(runStatus(of("succeeded", "succeeded"), "x")).toBe("succeeded");
  });
});
