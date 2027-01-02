import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { TreeMultiSelect, type TreeSelection, treeRules } from "./TreeMultiSelect";

describe("treeRules.countLabel", () => {
  it("names the unit, so a header's services never read against a service's nodes", () => {
    expect(treeRules.countLabel(1, "service", "services")).toBe("1 service");
    expect(treeRules.countLabel(2, "node")).toBe("2 nodes");
    expect(treeRules.countLabel(0, "node")).toBe("0 nodes");
  });
});

describe("the trigger", () => {
  const groups = [{ id: "s1", label: "api", title: "shop/staging/api", children: [{ id: "n1", label: "lab-a" }] }];
  const html = (value: TreeSelection) => renderToStaticMarkup(<TreeMultiSelect label="Service" groups={groups} value={value} onChange={() => {}} />);

  it("shows the full path of what is selected", () => {
    const out = html({ groups: ["s1"], leaves: [] });
    expect(out).toContain(">shop/staging/api</span>");
    expect(out).toContain('title="shop/staging/api"');
    expect(html({ groups: [], leaves: [{ group: "s1", leaf: "n1" }] })).toContain(">shop/staging/api · lab-a</span>");
    expect(html({ groups: [], leaves: [] })).toContain(">All</span>");
  });
});
