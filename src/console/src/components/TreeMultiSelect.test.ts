import { describe, expect, it } from "vitest";

import { treeRules } from "./TreeMultiSelect";

describe("treeRules.countLabel", () => {
  it("names the unit, so a header's services never read against a service's nodes", () => {
    expect(treeRules.countLabel(1, "service", "services")).toBe("1 service");
    expect(treeRules.countLabel(2, "node")).toBe("2 nodes");
    expect(treeRules.countLabel(0, "node")).toBe("0 nodes");
  });
});
