import { describe, expect, it } from "vitest";

import type { Site } from "../../api/ingress";
import { hstsOff } from "./HstsOff";

const site = (domain: string, hsts: boolean | undefined, tls = "acme", cluster = "c1") =>
  ({ name: domain.split(".")[0], config: { spec: { domains: [domain], tls, hsts }, placement: { kind: "cluster", cluster_id: cluster } } }) as unknown as Site;

describe("hstsOff", () => {
  it("names the HTTPS endpoints of the cluster that have it off", () => {
    const sites = [site("shop.example.com", false), site("api.example.com", false), site("www.example.com", true), site("old.example.com", undefined), site("plain.example.com", false, "off"), site("far.example.com", false, "acme", "c2")];
    expect(hstsOff(sites, "c1")).toEqual(["api.example.com", "shop.example.com"]);
    expect(hstsOff([], "c1")).toEqual([]);
  });
});
