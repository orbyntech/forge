import { describe, expect, it } from "vitest";

import { sentence, stateLabel, upFor, uptime } from "./format";

describe("uptime", () => {
  it("shows minutes under an hour", () => {
    expect(uptime(0)).toBe("0m");
    expect(uptime(59 * 60 + 59)).toBe("59m");
  });

  it("shows hours and minutes under a day", () => {
    expect(uptime(3600)).toBe("1h 0m");
    expect(uptime(5 * 3600 + 7 * 60)).toBe("5h 7m");
  });

  it("shows days and hours from a day up", () => {
    expect(uptime(86400)).toBe("1d 0h");
    expect(uptime(3 * 86400 + 4 * 3600 + 59 * 60)).toBe("3d 4h");
  });
});

describe("stateLabel", () => {
  it("reads snake_case states as words", () => {
    expect(stateLabel("awaiting_approval")).toBe("awaiting approval");
    expect(stateLabel("rolled_back")).toBe("rolled back");
    expect(stateLabel("some_new_state")).toBe("some new state");
  });

  it("keeps plain states and defaults a missing one", () => {
    expect(stateLabel("running")).toBe("running");
    expect(stateLabel("")).toBe("unknown");
    expect(stateLabel(undefined)).toBe("unknown");
  });
});

describe("upFor", () => {
  const now = 1_000_000_000_000;

  it("counts from the start time", () => {
    expect(upFor(now - 30_000, now)).toBe("up 30s");
    expect(upFor(now - (2 * 3600 + 5 * 60) * 1000, now)).toBe("up 2h 5m");
  });

  it("is null when the start is unknown", () => {
    expect(upFor(undefined, now)).toBeNull();
    expect(upFor(0, now)).toBeNull();
    expect(upFor(now + 3_600_000, now)).toBeNull();
  });
});

describe("sentence", () => {
  it("makes a sentence of the server's words", () => {
    expect(sentence("you do not have `remote.approve` here")).toBe('You do not have "remote.approve" here.');
    expect(sentence(" Is it closed? ")).toBe("Is it closed?");
    expect(sentence("")).toBe("");
  });
});
