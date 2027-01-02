import { describe, expect, it } from "vitest";

import { boundsOf, columnWidths, gridText, moveIn, sliceGrid, type GridData } from "./resultGrid";

const data: GridData = {
  columns: ["ts", "message", "id"],
  rows: [
    ["1", 'say "hi", you', null],
    ["2", "two\nlines", ""],
    ["3", "a\tb", "x"],
  ],
};

describe("selection", () => {
  it("covers the same cells whichever way it was dragged", () => {
    const b = { top: 0, left: 1, bottom: 2, right: 2 };
    expect(boundsOf({ from: { row: 2, col: 1 }, to: { row: 0, col: 2 } })).toEqual(b);
    expect(sliceGrid(data, { ...b, bottom: 0 })).toEqual({ columns: ["message", "id"], rows: [['say "hi", you', null]] });
  });

  it("stays inside the grid", () => {
    const size = { rows: 3, cols: 3 };
    expect(moveIn({ row: 0, col: 0 }, -1, -5, size)).toEqual({ row: 0, col: 0 });
    expect(moveIn({ row: 1, col: 1 }, 50, 1, size)).toEqual({ row: 2, col: 2 });
  });
});

describe("gridText", () => {
  it("writes CSV that keeps quotes, line breaks and the difference between NULL and empty", () => {
    expect(gridText(data, "csv", true)).toBe('ts,message,id\r\n1,"say ""hi"", you",\r\n2,"two\nlines",""\r\n3,a\tb,x');
  });

  it("quotes text that starts with a quote, which would swallow the cells after it", () => {
    expect(gridText({ columns: ["a", "b"], rows: [['"GET /', "x"]] }, "txt", false)).toBe('"""GET /"\tx');
  });

  it("does not let a spreadsheet run a cell", () => {
    expect(gridText({ columns: ["a"], rows: [["=1+1"], ["-5"]] }, "txt", false)).toBe("'=1+1\n-5");
    const one = (v: string) => gridText({ columns: ["a"], rows: [[v]] }, "csv", false);
    expect(one("=1+1")).toBe("'=1+1");
    expect(one('@SUM("a")')).toBe('"\'@SUM(""a"")"');
    expect(one("-12.5")).toBe("-12.5");
    expect(one("+3e4")).toBe("+3e4");
  });

  it("writes tab-separated text", () => {
    expect(gridText(data, "txt", false)).toBe('1\tsay "hi", you\t\n2\t"two\nlines"\t\n3\t"a\tb"\tx');
  });

  it("writes JSON with every column, also when names repeat", () => {
    expect(JSON.parse(gridText({ columns: ["n", "n", "n_2"], rows: [["1", null, "3"]] }, "json", false))).toEqual([{ n: "1", n_2: null, n_2_2: "3" }]);
  });
});

it("keeps columns readable", () => {
  const [short, long] = columnWidths({ columns: ["a", "b"], rows: [["1", "x".repeat(500)]] });
  expect(short).toBe(56);
  expect(long).toBe(320);
});
