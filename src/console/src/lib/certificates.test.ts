import { describe, expect, it } from "vitest";

import type { EdgeCert, Site } from "../api/ingress";
import { certState, certificateName, endpointCertificate, needsSomeone, siteCertificates } from "./certificates";

const DAY = 86_400_000;
const names = ["shop.example.com", "www.shop.example.com", "api.shop.example.com"];
const state = (c: EdgeCert | undefined) => certState(c, names, 0);
const site = (edges: Record<string, EdgeCert | undefined>, over: object = {}) =>
  ({
    id: "s1",
    name: "shop",
    config: { spec: { tls: "acme", domains: names }, edges: Object.keys(edges) },
    edge_status: Object.fromEntries(Object.entries(edges).map(([id, cert]) => [id, { status: "applied", cert }])),
    ...over,
  }) as unknown as Site; // Only the fields the functions read.

describe("certState", () => {
  it("names the domains a certificate leaves out, and why", () => {
    const s = state({ days_left: 60, uncovered: ["api.shop.example.com"], renew_error: "DNS has no record" });
    expect([s.kind, s.tone, s.label]).toEqual(["incomplete", "warn", "2 of 3 domains"]);
    expect(s.why).toBe("HTTPS fails for api.shop.example.com: the certificate does not cover it. The last renewal failed: DNS has no record");
    // Taken off the endpoint, but still on the edge.
    expect(state({ days_left: 60, uncovered: ["old.example.com"] }).label).toBe("3 of 4 domains");
  });

  it("puts an expired certificate first and a failed renewal before the days", () => {
    expect(state({ days_left: -1, uncovered: ["www.shop.example.com"] }).kind).toBe("expired");
    expect(state({ days_left: 40, renew_error: "refused" })).toMatchObject({ kind: "failing", tone: "bad", days: 40 });
    expect(state({ days_left: 14 }).kind).toBe("soon");
    expect(state({ days_left: 15 }).kind).toBe("ok");
  });

  it("counts the days from the end date, as the record can be old", () => {
    expect(state({ days_left: 40, not_after: 3 * DAY + 5 })).toMatchObject({ days: 3, kind: "soon" });
    expect(state({ days_left: 40, not_after: -1 }).kind).toBe("expired");
  });

  it("does not call for someone when nothing is known", () => {
    expect([undefined, { missing: true }, { error: "agent offline" }, { days_left: 60, error: "agent offline" }].map((c) => [state(c).kind, needsSomeone(state(c))])).toEqual([
      ["unchecked", false],
      ["missing", false],
      ["unread", false],
      ["ok", false],
    ]);
  });
});

describe("certificates of endpoints", () => {
  it("shows the worst edge and the fewest days", () => {
    const got = endpointCertificate(site({ a: { days_left: 80 }, b: { days_left: 70, renew_error: "refused" }, c: undefined }));
    expect([got.worst?.kind, got.days]).toEqual(["failing", 70]);
    expect(endpointCertificate(site({}))).toEqual({ worst: undefined, days: undefined });
  });

  it("lists one for each edge that still has it", () => {
    const now = 10 * DAY;
    const ids = (s: Site) => siteCertificates([s], (id) => `lab-${id}`, now).map((c) => [c.id, c.name]);
    expect(ids(site({ a: { days_left: 80, checked_at: now }, b: { days_left: 80, checked_at: now - 2 * DAY }, c: undefined }))).toEqual([["s1@a", "shop on lab-a"]]);
    expect(ids(site({}, { edge_status: { a: { status: "removed", cert: { days_left: 80, checked_at: now } } } }))).toEqual([]);
    expect(ids(site({ a: { checked_at: now } }, { config: { spec: { tls: "uploaded", domains: names }, edges: ["a"] } }))).toEqual([]);
  });

  it("names every id", () => {
    const known = { sites: [site({})], uploaded: [{ id: "c1", name: "shop 2026" }], nodeName: (id: string) => `lab-${id}` };
    expect(["s1@a", "gone@a", "c1", "c2"].map((id) => certificateName(id, known))).toEqual(["shop on lab-a", "endpoint gone on lab-a", "shop 2026", "certificate c2"]);
  });
});
