import { expect, it } from "vitest";

import { versionKey } from "./agentRow";

it("sorts versions by number, a candidate before its release", () => {
  const sorted = ["0.0.10", "0.0.9", "0.1.0", "0.0.10-rc-02", ""].sort((a, b) => (versionKey(a) > versionKey(b) ? 1 : -1));
  expect(sorted).toEqual(["0.0.9", "0.0.10-rc-02", "0.0.10", "0.1.0", ""]);
});
