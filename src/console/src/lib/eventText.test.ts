import { describe, expect, it } from "vitest";

import type { LiveEvent } from "../api/types";
import { dayLabel, eventElapsed, eventLine, eventState, titleParts } from "./eventText";
import { normEvent } from "./liveEvent";

const job = (over: Record<string, unknown> = {}): LiveEvent =>
  normEvent({
    type: "job", id: "j1", job_id: "0197aaaa-1111", at: 43_000, kind: "agent.command", status: "running", title: "Deploy shop-api", step: "await_result", step_label: "Health check",
    service: { id: "s1", name: "shop-api" }, environment: { id: "v1", name: "staging" }, node: { id: "n1", name: "lab-a" }, created_at: 500, started_at: 1000, finished_at: null, ...over,
  })!;

describe("eventState", () => {
  it("says what a job is doing and how it ended", () => {
    expect(eventState(job())).toBe("Running: health check");
    expect(eventState(job({ step_label: null }))).toBe("Running");
    expect(eventState(job({ step_label: "DNS update" }))).toBe("Running: DNS update");
    expect(eventState(job({ status: "queued" }))).toBe("Queued");
    expect(eventState(job({ status: "succeeded", finished_at: 43_000 }))).toBe("Succeeded in 42s");
    expect(eventState(job({ status: "failed", finished_at: 13_000 }))).toBe("Failed at health check after 12s");
    expect(eventState(job({ status: "cancelled", finished_at: 13_000 }))).toBe("Cancelled after 12s");
  });

  it("leaves the duration out when the server sent no times", () => {
    expect(eventState(job({ status: "succeeded", created_at: null, started_at: null }))).toBe("Succeeded");
  });
});

describe("eventElapsed", () => {
  it("runs while the job runs, and never backwards when the browser clock is behind", () => {
    expect(eventElapsed(job(), 61_000)).toBe(60_000);
    expect(eventElapsed(job(), 0)).toBe(42_000);
    expect(eventElapsed(job({ status: "succeeded", finished_at: 11_000 }), 99_000)).toBe(10_000);
  });
});

describe("titleParts", () => {
  it("links the names in the title and lists the others after it", () => {
    const { parts, rest } = titleParts(job());
    expect(parts.map((p) => [p.text, p.ref?.kind])).toEqual([["Deploy ", undefined], ["shop-api", "service"]]);
    expect(rest.map((r) => r.name)).toEqual(["staging", "lab-a"]);
  });

  it("matches whole names only", () => {
    const { parts, rest } = titleParts(job({ service: { id: "s2", name: "shop" } }));
    expect(parts).toEqual([{ text: "Deploy shop-api" }]);
    expect(rest[0]?.name).toBe("shop");
  });

  it("keeps words in the title to open the job with", () => {
    expect(titleParts(job({ title: "shop-api" })).parts).toEqual([{ text: "shop-api" }]);
  });
});

describe("eventLine", () => {
  it("has the reason, and no raw id, kind or step", () => {
    const line = eventLine(job({ status: "failed", severity: "failure", finished_at: 13_000, error: "exit code 137, out of memory" }));
    expect(line).toBe("Deploy shop-api · staging · lab-a: Failed at health check after 12s: exit code 137, out of memory");
    expect(eventLine(job({ step_label: null }))).not.toMatch(/agent\.command|await_result|0197/);
  });
});

describe("dayLabel", () => {
  it("names today and yesterday", () => {
    const now = new Date(2026, 11, 26, 0, 30).getTime();
    expect(dayLabel(now, now)).toBe("Today");
    expect(dayLabel(now - 3_600_000, now)).toBe("Yesterday");
    expect(dayLabel(now - 3 * 86_400_000, now)).toMatch(/23/);
  });
});
