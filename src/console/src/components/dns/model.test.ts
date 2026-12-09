import { describe, expect, it } from "vitest";

import { fromWire, relName, toWire, ttlText } from "./model";

describe("toWire", () => {
  it("passes plain address records through, trimmed", () => {
    expect(toWire("A", " 192.0.2.10 ", 10)).toBe("192.0.2.10");
  });

  it("quotes TXT values and escapes inner quotes", () => {
    expect(toWire("TXT", 'v=spf1 "x" ~all', 10)).toBe('"v=spf1 \\"x\\" ~all"');
    expect(toWire("TXT", '"already quoted"', 10)).toBe('"already quoted"');
  });

  it("makes target hostnames absolute", () => {
    expect(toWire("CNAME", "app.example.com", 10)).toBe("app.example.com.");
    expect(toWire("NS", "ns1.example.com.", 10)).toBe("ns1.example.com.");
  });

  it("prefixes the priority for MX and SRV", () => {
    expect(toWire("MX", "mail.example.com", 5)).toBe("5 mail.example.com.");
    expect(toWire("SRV", "5 5060 sip.example.com", 10)).toBe("10 5 5060 sip.example.com.");
  });
});

describe("fromWire", () => {
  it("splits off the priority and strips the trailing dot", () => {
    expect(fromWire("MX", "5 mail.example.com.")).toEqual({ value: "mail.example.com", priority: 5 });
  });

  it("unquotes TXT values", () => {
    expect(fromWire("TXT", '"v=spf1 \\"x\\" ~all"')).toEqual({ value: 'v=spf1 "x" ~all', priority: 10 });
  });

  it("round-trips what toWire produces", () => {
    for (const [type, value, priority] of [
      ["A", "192.0.2.10", 10],
      ["CNAME", "app.example.com", 10],
      ["MX", "mail.example.com", 20],
      ["TXT", 'say "hi"', 10],
    ] as const) {
      expect(fromWire(type, toWire(type, value, priority))).toEqual({ value, priority });
    }
  });
});

describe("relName", () => {
  it("names the apex @ and strips the zone suffix", () => {
    expect(relName("example.com.", "example.com.")).toBe("@");
    expect(relName("shop.example.com.", "example.com.")).toBe("shop");
    expect(relName("other.test.", "example.com.")).toBe("other.test.");
  });
});

describe("ttlText", () => {
  it("uses the largest whole unit", () => {
    expect(ttlText(86400)).toBe("1d");
    expect(ttlText(7200)).toBe("2h");
    expect(ttlText(300)).toBe("5m");
    expect(ttlText(45)).toBe("45s");
  });
});
