import { describe, expect, it } from "vitest";

import { layoutOf, meshNetworkName, overlaps, validSubnet } from "./subnet";

describe("validSubnet", () => {
  it("accepts /16 to /24 with octets up to 255", () => {
    expect(validSubnet("10.42.0.0/16")).toBe(true);
    expect(validSubnet(" 10.42.0.0/24 ")).toBe(true);
  });

  it("refuses other prefixes, bad octets and junk", () => {
    expect(validSubnet("10.42.0.0/15")).toBe(false);
    expect(validSubnet("10.42.0.0/25")).toBe(false);
    expect(validSubnet("10.256.0.0/16")).toBe(false);
    expect(validSubnet("10.42.0.0")).toBe(false);
    expect(validSubnet("")).toBe(false);
  });
});

describe("layoutOf", () => {
  it("lays out a large subnet in /24 blocks", () => {
    const l = layoutOf("10.42.0.0/16");
    expect(l.rows.map((r) => r.range)).toEqual(["10.42.0.1 – 10.42.0.15", "10.42.0.16 – 10.42.0.254", "10.42.1.0 – 10.42.1.255", "10.42.10.0 onward · 246 blocks"]);
    expect(l.rows[3]?.label).toBe("Instance blocks (/24 per node)");
    expect(l.maxNodes).toBe(239);
    expect(l.services).toBe(256);
  });

  it("lays out a small subnet in /28 blocks", () => {
    const l = layoutOf("192.0.2.0/24");
    expect(l.rows.map((r) => r.range)).toEqual(["192.0.2.1 – 192.0.2.15", "192.0.2.16 – 192.0.2.31", "192.0.2.32 – 192.0.2.95", "192.0.2.96 onward · 10 blocks"]);
    expect(l.maxNodes).toBe(10);
    expect(l.services).toBe(64);
  });

  it("handles a base address above 128.0.0.0 without going negative", () => {
    expect(layoutOf("198.51.100.0/24").rows[0]?.range).toBe("198.51.100.1 – 198.51.100.15");
  });
});

describe("overlaps", () => {
  it("finds shared addresses", () => {
    expect(overlaps("10.42.0.0/16", "10.42.5.0/24")).toBe(true);
    expect(overlaps("10.42.5.0/24", "10.42.0.0/16")).toBe(true);
  });

  it("aligns an unaligned address to its network", () => {
    expect(overlaps("10.42.0.7/24", "10.42.0.200/24")).toBe(true);
  });

  it("keeps neighbours apart", () => {
    expect(overlaps("10.42.0.0/24", "10.42.1.0/24")).toBe(false);
    expect(overlaps("192.0.2.0/24", "198.51.100.0/24")).toBe(false);
  });
});

describe("meshNetworkName", () => {
  it("uses the first six alphanumerics of the cluster id, lower-cased", () => {
    expect(meshNetworkName("AB-cd_EF12-34")).toBe("forge-forgeabcdef");
  });
});
