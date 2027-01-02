import { describe, expect, it } from "vitest";

import { splitCode } from "./CodeText";

const codes = (t: string) => splitCode(t).flatMap((p) => (p.code ? [p.text] : []));

describe("text with code in it", () => {
  it("finds the code in the server's sentences", () => {
    expect(splitCode("it leaves a program running in the background (`&`)")).toEqual([
      { code: false, text: "it leaves a program running in the background (" },
      { code: true, text: "&" },
      { code: false, text: ")" },
    ]);
    expect(codes("the shell fills in a part of it (`$`, `` ` ``)")).toEqual(["$", "`"]);
    expect(codes("it reads or writes files with `<` or `>`")).toEqual(["<", ">"]);
    expect(codes("it ends with a `\\` ")).toEqual(["\\"]);
  });

  it("changes no text without a pair", () => {
    for (const t of ["", "plain", "one ` alone", "`` two"]) expect(splitCode(t).map((p) => p.text).join("")).toBe(t);
    expect(codes("one ` alone")).toEqual([]);
  });
});
