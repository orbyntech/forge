import { describe, expect, it } from "vitest";

import { diffLines } from "./diff";

describe("diffLines", () => {
  it("marks identical text as all same", () => {
    expect(diffLines("a\nb", "a\nb")).toEqual([
      { op: "same", text: "a", a: 1, b: 1 },
      { op: "same", text: "b", a: 2, b: 2 },
    ]);
  });

  it("finds an inserted and a removed line with their line numbers", () => {
    expect(diffLines("a\nb\nc", "a\nx\nc")).toEqual([
      { op: "same", text: "a", a: 1, b: 1 },
      { op: "del", text: "b", a: 2 },
      { op: "add", text: "x", b: 2 },
      { op: "same", text: "c", a: 3, b: 3 },
    ]);
    expect(diffLines("a\nc", "a\nb\nc")).toEqual([
      { op: "same", text: "a", a: 1, b: 1 },
      { op: "add", text: "b", b: 2 },
      { op: "same", text: "c", a: 2, b: 3 },
    ]);
  });

  it("aligns on the longest common subsequence", () => {
    const ops = diffLines("a\nb\nc\nd", "b\nc\nd\ne").map((l) => `${l.op}:${l.text}`);
    expect(ops).toEqual(["del:a", "same:b", "same:c", "same:d", "add:e"]);
  });

  it("falls back to remove-then-add past the cell cap", () => {
    const ops = diffLines("p\na\nb\ns", "p\nb\na\ns", 1).map((l) => `${l.op}:${l.text}`);
    expect(ops).toEqual(["same:p", "del:a", "del:b", "add:b", "add:a", "same:s"]);
  });
});
