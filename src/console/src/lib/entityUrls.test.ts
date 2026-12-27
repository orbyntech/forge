import { describe, expect, it } from "vitest";

import { entityOf, hasNames, indexEntities, isUnknownName, type NamedEntity, slugOf, toIds, toNames } from "./entityUrls";

const id = (n: number) => `01a2b836-0000-7000-8000-${String(n).padStart(12, "0")}`;
const ALL: NamedEntity[] = [
  { kind: "node", id: id(2), name: "lab-a.example" },
  { kind: "node", id: id(1), name: "Web 1" },
  { kind: "node", id: id(3), name: "web-1" },
  { kind: "cluster", id: id(10), name: "Core" },
  { kind: "cluster", id: id(11), name: "none" },
  { kind: "project", id: id(20), name: "Shop" },
  { kind: "environment", id: id(30), name: "production", within: id(20) },
  { kind: "environment", id: id(31), name: "staging", within: id(20) },
  { kind: "service", id: id(40), name: "api", within: id(30) },
  { kind: "service", id: id(41), name: "api", within: id(31) },
  { kind: "service", id: id(42), name: "hidden-env", within: id(99) },
  { kind: "stack", id: id(50), name: "blog", within: id(30) },
  { kind: "site", id: id(60), name: "shop.example.com" },
];
const index = indexEntities(ALL);
const u = (p: string) => new URL(p, "https://forge.example");
const shown = (p: string) => {
  const r = toNames(u(p), index) ?? u(p);
  return r.pathname + r.search + r.hash;
};
const read = (p: string) => {
  const r = toIds(u(p), index) ?? u(p);
  return r.pathname + r.search + r.hash;
};

describe("slugOf", () => {
  it("keeps readable characters and refuses words that are pages or ids", () => {
    expect(slugOf(" My Shop (EU) ")).toBe("my-shop-eu");
    expect(slugOf("Büro")).toBe("büro");
    expect(slugOf("..")).toBe("");
    expect(slugOf("New")).toBe("");
    expect(slugOf(id(1))).toBe("");
  });
});

describe("addresses", () => {
  it.each([
    [`/nodes/${id(2)}?tab=files#x`, "/nodes/lab-a.example?tab=files#x"],
    [`/nodes/${id(2)}/containers/web-1`, "/nodes/lab-a.example/containers/web-1"],
    [`/clusters/${id(10)}`, "/clusters/core"],
    [`/projects/${id(20)}`, "/projects/shop"],
    [`/projects/${id(20)}/env/${id(31)}?tab=settings`, "/projects/shop/env/staging?tab=settings"],
    [`/services/${id(40)}`, "/services/shop/production/api"],
    [`/services/${id(41)}?tab=logs`, "/services/shop/staging/api?tab=logs"],
    [`/stacks/${id(50)}`, "/stacks/shop/production/blog"],
    [`/ingress/endpoints/${id(60)}`, "/ingress/endpoints/shop.example.com"],
    [`/services?cluster=${id(10)}&env=${id(30)}&q=a%20b`, "/services?cluster=core&env=shop/production&q=a%20b"],
    [`/logs?nodes=${id(1)}%2C${id(2)}`, "/logs?nodes=web-1,lab-a.example"],
  ])("%s ⇄ %s", (ids, names) => {
    expect(shown(ids)).toBe(names);
    expect(decodeURIComponent(read(names))).toBe(decodeURIComponent(ids));
  });

  it("gives the plain name to the oldest of two and tells the other apart", () => {
    expect(shown(`/nodes/${id(1)}`)).toBe("/nodes/web-1");
    expect(shown(`/nodes/${id(3)}`)).toBe("/nodes/web-1-000003");
    expect(read("/nodes/web-1-000003")).toBe(`/nodes/${id(3)}`);
  });

  it("leaves alone what has no name, pages, ids and other windows", () => {
    for (const p of [`/nodes/${id(9)}`, `/services/${id(42)}`, `/clusters/${id(11)}`, "/clusters/new", "/projects/unassigned", "/stacks/new-container", "/services?cluster=none", `/popout/terminal?node=${id(1)}`]) {
      expect(shown(p)).toBe(p);
      expect(read(p)).toBe(p);
    }
  });

  it("reads non-Latin names back", () => {
    const i = indexEntities([{ kind: "project", id: id(1), name: "Büro" }]);
    const out = toNames(u(`/projects/${id(1)}`), i)!;
    expect(out.pathname).toBe("/projects/b%C3%BCro");
    expect(toIds(out, i)!.pathname).toBe(`/projects/${id(1)}`);
  });

  it("follows a rename and still reads the former name", () => {
    const later = indexEntities([{ kind: "cluster", id: id(10), name: "Edge" }], index);
    expect(toNames(u(`/clusters/${id(10)}`), later)!.pathname).toBe("/clusters/edge");
    expect(toIds(u("/clusters/core"), later)!.pathname).toBe(`/clusters/${id(10)}`);
  });
});

describe("paths", () => {
  it("knows which entity a path opens and which name leads nowhere", () => {
    expect(entityOf(`/services/${id(40)}`)).toEqual({ kind: "service", id: id(40) });
    expect(entityOf(`/projects/${id(20)}/env/${id(30)}`)).toEqual({ kind: "environment", id: id(30) });
    expect([entityOf("/nodes/add"), entityOf("/jobs")]).toEqual([null, null]);
    expect(["/nodes/gone", "/services/a/b/c", "/projects/unassigned", "/services", `/nodes/${id(1)}`].map(isUnknownName)).toEqual([true, true, false, false, false]);
  });
});

describe("hasNames", () => {
  it("is true only when names must be looked up", () => {
    expect(["/nodes/lab-a", "/services/shop/production/api", "/services?env=shop/production"].map((p) => hasNames(u(p)))).toEqual([true, true, true]);
    expect([`/nodes/${id(1)}`, "/nodes", "/nodes/add", "/services?cluster=none&q=x", "/popout/terminal?node=x", "/jobs"].map((p) => hasNames(u(p)))).toEqual([false, false, false, false, false, false]);
  });
});
