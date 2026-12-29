import { expect, it } from "vitest";

import { shortId } from "./shortId";

it("tells ids apart that were made together", () => {
  const a = shortId("01a2b3c4-0000-7000-8000-0000000000aa");
  const b = shortId("01a2b3c4-0000-7000-8000-0000000000bb");

  expect(a).toBe("…000000aa");
  expect(b).not.toBe(a);
});

it("keeps the start of a container id, and short ids whole", () => {
  expect(shortId("4f5e6d7c8b9a0f1e2d3c")).toBe("4f5e6d7c8b9a");
  expect(shortId("lab-a")).toBe("lab-a");
  expect(shortId("")).toBe("");
});
