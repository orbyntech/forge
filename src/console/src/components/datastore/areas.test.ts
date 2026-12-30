import { describe, expect, it } from "vitest";

import { ages, keptText } from "./areas";

describe("the data store page", () => {
  it("offers no age below the smallest one the server accepts", () => {
    expect(ages(7)).toEqual({ options: [7, 30, 90, 180, 365], start: 90 });
    expect(ages(1)).toEqual({ options: [1, 7, 30, 90, 180, 365], start: 1 });
  });

  it("says how long entries are kept", () => {
    expect(keptText({ area: "activity", keep_days: 14 })).toBe("14 days");
    expect(keptText({ area: "jobs", keep_days: null })).toBe("Until cleared");
    expect(keptText({ area: "audit_log", keep_days: null })).toBe("Always");
  });
});
