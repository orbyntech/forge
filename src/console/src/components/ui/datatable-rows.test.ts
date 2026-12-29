import { describe, expect, it } from "vitest";

import { arrange, pageBounds } from "./datatable-rows";

interface R {
  g: string;
  n: string;
  v: number;
}
const rows: R[] = [
  { g: "b", n: "one", v: 1 },
  { g: "a", n: "two", v: 5 },
  { g: "b", n: "three", v: 9 },
  { g: "c", n: "four", v: 7 },
  { g: "a", n: "five", v: 2 },
];
const names = (r: R[]) => r.map((x) => x.n);
const v = (r: R) => r.v;
const g = (r: R) => r.g;

describe("arrange", () => {
  it("sorts a flat list and leaves the input alone", () => {
    expect(names(arrange(rows, v, -1, null, null))).toEqual(["three", "four", "two", "five", "one"]);
    expect(names(arrange(rows, undefined, 1, null, null))).toEqual(["one", "two", "three", "four", "five"]);
    expect(rows[0]?.n).toBe("one");
  });

  it("keeps groups together, in the order of their keys", () => {
    expect(names(arrange(rows, v, -1, g, null))).toEqual(["two", "five", "three", "one", "four"]);
  });

  it("sorts the groups by their own value, the same way round as the rows", () => {
    const total = { of: (m: R[], c: string | null) => (c === "v" ? m.reduce((s, r) => s + r.v, 0) : (m[0]?.g ?? "")), column: "v" };
    expect(names(arrange(rows, v, -1, g, total))).toEqual(["three", "one", "two", "five", "four"]);
    expect(names(arrange(rows, v, 1, g, total))).toEqual(["five", "two", "four", "one", "three"]);
  });

  it("puts rows and groups without a value last, both ways round", () => {
    const some = (r: R) => (r.n === "three" ? null : r.v);
    expect(names(arrange(rows, some, -1, null, null))).toEqual(["four", "two", "five", "one", "three"]);
    expect(names(arrange(rows, some, 1, null, null))).toEqual(["one", "five", "two", "four", "three"]);

    const total = { of: (m: R[]) => (m[0]?.g === "c" ? null : (m[0]?.g ?? null)), column: "v" };
    expect(arrange(rows, v, -1, g, total).at(-1)?.g).toBe("c");
    expect(arrange(rows, v, 1, g, total).at(-1)?.g).toBe("c");
  });
});

describe("pageBounds", () => {
  it("keeps small groups whole", () => {
    expect(pageBounds(arrange(rows, v, 1, g, null), 3, g)).toEqual([
      [0, 2],
      [2, 5],
    ]);
    expect(pageBounds([], 10, null)).toEqual([[0, 0]]);
  });
});
