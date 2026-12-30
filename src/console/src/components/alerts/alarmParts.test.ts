import { describe, expect, it } from "vitest";

import { minutesUntil } from "./alarmParts";

describe("minutesUntil", () => {
  it("rounds up and never says zero", () => {
    expect(minutesUntil(240_000, 0)).toBe("4 min");
    expect(minutesUntil(60_001, 0)).toBe("2 min");
    expect(minutesUntil(0, 5_000)).toBe("1 min");
  });
});
