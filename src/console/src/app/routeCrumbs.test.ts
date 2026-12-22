import { describe, expect, it } from "vitest";

import { routeCrumbs, segmentLabel } from "./routeCrumbs";

const items = [
  { to: "/", label: "Overview" },
  { to: "/stacks", label: "Stacks" },
  { to: "/nodes", label: "Nodes" },
];

describe("segmentLabel", () => {
  it("names new and add pages after their section", () => {
    expect(segmentLabel("new", "Stacks")).toBe("New stack");
    expect(segmentLabel("new-container", "Stacks")).toBe("New container");
    expect(segmentLabel("add", "Nodes")).toBe("Add node");
  });

  it("shortens ids and decodes the rest", () => {
    expect(segmentLabel("0f3c2a1b-1111-4222-8333-944455556666", "Stacks")).toBe("0f3c2a1b");
    expect(segmentLabel("my%20stack", "Stacks")).toBe("my stack");
    expect(segmentLabel("%E0%A4%A", "Stacks")).toBe("%E0%A4%A");
  });
});

describe("routeCrumbs", () => {
  it("links the section and labels the segment", () => {
    expect(routeCrumbs("/stacks/new", items)).toEqual([{ label: "Stacks", to: "/stacks" }, { label: "New stack" }]);
    expect(routeCrumbs("/stacks", items)).toEqual([{ label: "Stacks" }]);
    expect(routeCrumbs("/", items)).toEqual([{ label: "Overview" }]);
    expect(routeCrumbs("/nowhere", [])).toEqual([{ label: "Orbyn Forge" }]);
  });
});
