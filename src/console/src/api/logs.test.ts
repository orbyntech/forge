import { describe, expect, it } from "vitest";

import { tailDelay } from "./logs";

describe("tailDelay", () => {
  it("polls every 2 s at first, and again after a new event", () => {
    expect([0, 1, 2, 3, 4].map(tailDelay)).toEqual([2000, 2000, 2000, 2000, 2000]);
  });

  it("slows down step by step to 10 s", () => {
    expect([5, 6, 7, 8, 9, 500].map(tailDelay)).toEqual([4000, 6000, 8000, 10_000, 10_000, 10_000]);
  });
});
