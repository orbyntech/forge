import { describe, expect, it } from "vitest";

import { type RouteRule, type SiteSpec, defaultProxy, normSite } from "../../api/ingress";
import { type EndpointForm, blankSpec, formFromSite, formProblems, hstsSwitch, toBody } from "./endpointForm";
import { objectStorage } from "./endpointOptions";

/** A row as the server sends it. */
const stored = (spec: Partial<SiteSpec>) => {
  const site = normSite({
    id: "s1",
    name: "shop",
    config: { spec: { domains: ["shop.example.com"], upstreams: ["192.0.2.10:8080"], tls: "off", ...spec }, placement: { kind: "nodes", server_ids: ["lab-a"] }, edges: ["lab-a"], dns: null },
    edge_status: {},
  });
  if (!site) throw new Error("not a site");
  return site;
};
/** What goes over the wire: `undefined` is left out. */
const sent = (f: EndpointForm) => JSON.parse(JSON.stringify(toBody(f))) as SiteSpec;
const saved = (spec: Partial<SiteSpec>) => sent(formFromSite(stored(spec)));
const rule = (r: Partial<RouteRule>): RouteRule => ({ path: "/api/", match_kind: "prefix", kind: "proxy", upstreams: ["192.0.2.10:81"], standby: [], balance: "round_robin", websockets: true, ...r });
const NEW = ["default_site", "ignore_invalid_headers", "headers", "maintenance", "unavailable"];

describe("options agents before 0.1.13 refuse", () => {
  it("are left out at their default", () => {
    const body = saved({ rules: [rule({})] });
    expect(Object.keys(body).filter((k) => NEW.includes(k))).toEqual([]);
    expect(Object.keys(body.proxy ?? {})).toEqual(["preserve_host", "strip_prefix", "read_timeout_s", "connect_timeout_s", "buffering"]);
    expect(Object.keys(body.rules?.[0] ?? {}).filter((k) => ["access", "rate_limit", "rate_burst"].includes(k))).toEqual([]);

    // Switched on and off again, or set to the default by hand.
    const f = formFromSite(stored({}));
    const spec = { ...f.spec, default_site: false, ignore_invalid_headers: true, maintenance: false, headers: { nosniff: false, csp: " " }, proxy: { ...defaultProxy(), request_buffering: true, send_timeout_s: 60 } };
    const again = sent({ ...f, spec });
    expect(Object.keys(again).filter((k) => NEW.includes(k))).toEqual([]);
    expect(again.proxy).toEqual(defaultProxy());
  });

  it("come back as they were stored", () => {
    const proxy = { ...defaultProxy(), request_buffering: false, send_timeout_s: 600 };
    const options: Partial<SiteSpec> = {
      default_site: true,
      ignore_invalid_headers: false,
      headers: { nosniff: true, frame: "same_origin", referrer: "strict-origin", csp: "default-src 'self'" },
      maintenance: true,
      unavailable: { title: "Back at noon", message: "We are moving." },
      proxy,
    };
    expect(saved(options)).toMatchObject(options);
    expect(saved({ unavailable: {} }).unavailable).toEqual({});

    const [own, open, off] = saved({ rules: [rule({ proxy, access: { allow: ["private"] }, rate_limit: 5, rate_burst: 9 }), rule({ access: {}, rate_limit: 0 }), rule({ kind: "redirect", access: {}, rate_limit: 5 })] }).rules ?? [];
    expect(own).toMatchObject({ proxy, access: { allow: ["private"], deny: [] }, rate_limit: 5, rate_burst: 9 });
    expect(open).toMatchObject({ access: { allow: [], deny: [] }, rate_limit: 0 });
    expect(Object.keys(off ?? {}).filter((k) => ["access", "rate_limit"].includes(k))).toEqual([]);
  });

  it("are checked against the server's limits", () => {
    const f = formFromSite(stored({}));
    const problems = (spec: Partial<SiteSpec>) => formProblems({ ...f, spec: { ...f.spec, ...spec } });
    expect(problems({})).toEqual([]);
    expect(problems({ headers: { csp: 'default-src "x"' } })).toHaveLength(1);
    expect(problems({ unavailable: { title: "x".repeat(121), html: "ä".repeat(33 * 1024) } })).toHaveLength(2);
    expect(problems({ proxy: { ...defaultProxy(), send_timeout_s: 0 } })).toHaveLength(1);

    // A path that only refuses addresses would be open to everybody else.
    const path = (access: RouteRule["access"], allow = ["192.0.2.0/24"]) => {
      const g = formFromSite(stored({ access: { deny: [], allow }, rules: [rule({ access })] }));
      return formProblems(g);
    };
    expect(path({ deny: ["198.51.100.8"], allow: [] })).toHaveLength(1);
    expect(path({ deny: ["198.51.100.8"], allow: ["0.0.0.0/0", "::/0"] })).toEqual([]);
    expect(path({ deny: [], allow: [] })).toEqual([]);
    expect(path({ deny: ["198.51.100.8"], allow: [] }, [])).toEqual([]);
  });
});

describe("query strings in the access log", () => {
  it("are masked on a new endpoint and always sent for a stored one", () => {
    expect(blankSpec().access_log_query).toBe("masked");
    expect(saved({}).access_log_query).toBe("full");
    expect(saved({ access_log_query: "off" }).access_log_query).toBe("off");
  });
});

it("keeps the server's own timeouts of a route stored without any", () => {
  const body = saved({ rules: [rule({})] });
  expect([body.proxy, body.rules?.[0]?.proxy].map((p) => [p?.read_timeout_s, p?.connect_timeout_s])).toEqual([
    [300, 5],
    [300, 5],
  ]);
});

it("sets an endpoint up for object storage and says what changed", () => {
  const first = objectStorage(blankSpec(), defaultProxy());
  expect(first.spec).toMatchObject({ ignore_invalid_headers: false, max_body_mb: 10_240, proxy: { request_buffering: false, buffering: false, read_timeout_s: 600, send_timeout_s: 600 } });
  expect(first.changes).toHaveLength(6);
  expect(first.changes).toContain("max request body 25 → 10240 MB");
  expect(objectStorage(first.spec, first.spec.proxy ?? defaultProxy()).changes).toEqual([]);
});

describe("hstsSwitch", () => {
  it("is off and disabled without TLS, whatever is stored", () => {
    expect(hstsSwitch({ tls: "off", hsts: true })).toMatchObject({ on: false, disabled: true });
    expect(hstsSwitch({ tls: "off" }).hint).toMatch(/Needs TLS/);
  });

  it("follows the stored choice with TLS, on by default", () => {
    expect(hstsSwitch({ tls: "acme" })).toEqual({ on: true, disabled: false });
    expect(hstsSwitch({ tls: "uploaded", hsts: false })).toEqual({ on: false, disabled: false });
  });

  it("is on for every endpoint of a cluster that turns it on", () => {
    expect(hstsSwitch({ tls: "acme" }, false)).toEqual({ on: false, disabled: false });
    expect(hstsSwitch({ tls: "acme", hsts: false }, true)).toEqual({ on: false, disabled: false });
    expect(hstsSwitch({ tls: "acme", hsts: true }, false)).toEqual({ on: true, disabled: false });
    // Left out, so that the server settles it the same way.
    expect(blankSpec().hsts).toBeUndefined();
  });
});
