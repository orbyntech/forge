import { describe, expect, it } from "vitest";

import { mergeNote } from "./mergeNote";

describe("mergeNote", () => {
  it("names left and right only when the versions are side by side", () => {
    expect(mergeNote(true)).toContain("Left: the file now");
    expect(mergeNote(false)).not.toMatch(/Left|Right/);
    expect(mergeNote(false)).toContain("Red lines are only in the file now");
    expect(mergeNote(null)).not.toMatch(/Left|Right|Red/);
  });
});
