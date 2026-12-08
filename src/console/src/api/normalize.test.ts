import { describe, expect, it } from "vitest";

import { normalizeLines } from "./hooks";

describe("normalizeLines", () => {
  it("accepts strings and line objects, drops the rest", () => {
    expect(normalizeLines(["a", { line: "b", t: 5, step: "s" }, { line: "c", t: "x", step: "" }, { nope: 1 }, null, 3])).toEqual([
      { line: "a" },
      { line: "b", t: 5, step: "s" },
      { line: "c", t: undefined, step: undefined },
    ]);
  });

  it("is an empty list for anything that is not an array", () => {
    for (const v of [undefined, null, "a", { line: "x" }]) expect(normalizeLines(v)).toEqual([]);
  });
});
