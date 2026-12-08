import { describe, expect, it } from "vitest";

import { uptime } from "./format";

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
