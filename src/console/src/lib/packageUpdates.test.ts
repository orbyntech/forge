import { describe, expect, it } from "vitest";

import { normUpdates } from "../api/packageUpdates";
import type { Service, UpdateRow } from "../api/types";
import { markSeen, newUpdates, pendingUpdates, servicesAffected, toSeen, updateText } from "./packageUpdates";

const row = (id: string, p: Partial<UpdateRow> = {}): UpdateRow =>
  normUpdates([{ installation_id: id, server_id: "n1", package: "nginx", name: "Nginx", installed: "1.28.0-1", candidate: "1.28.1-1", kind: "patch", ...p }])[0]!;
const ids = (rows: UpdateRow[]) => rows.map((r) => r.installation_id);

describe("newUpdates", () => {
  it("tells of each version once, and of a newer one again", () => {
    const first = [row("a"), row("b")];
    expect(ids(newUpdates(first, {}))).toEqual(["a", "b"]);

    const seen = markSeen(first, {});
    expect(newUpdates(first, seen)).toEqual([]);

    const later = [row("a", { candidate: "1.28.2-1" }), row("b")];
    expect(ids(newUpdates(later, seen))).toEqual(["a"]);

    // An older offer that comes back is not news.
    const both = markSeen(later, seen);
    expect(newUpdates(later, both)).toEqual([]);
    expect(newUpdates(first, both)).toEqual([]);
  });

  it("never tells of quiet or absent updates, nor marks them as seen", () => {
    const quiet = [row("a", { quiet: true }), row("b", { kind: null })];
    expect(newUpdates(quiet, {})).toEqual([]);
    expect(newUpdates([row("a")], markSeen(quiet, {}))).toHaveLength(1);
  });

  it("forgets installations that are gone and survives a broken store", () => {
    expect(markSeen([row("b")], { a: ["1"] })).toEqual({ b: ["1.28.1-1"] });
    expect(toSeen("x")).toEqual({});
    expect(toSeen({ a: ["1", 2], b: 3 })).toEqual({ a: ["1"] });
  });
});

describe("update rows", () => {
  it("puts major updates first", () => {
    expect(ids(pendingUpdates([row("r", { kind: "revision" }), row("p"), row("m", { kind: "major" }), row("n", { kind: "minor" })]))).toEqual(["m", "n", "p", "r"]);
  });

  it("shortens builds where the versions still differ", () => {
    expect(updateText({ installed: "5:29.10.2-1~noble", candidate: "5:29.11.0-1~noble", kind: "minor" })).toBe("29.10.2 → 29.11.0");
    expect(updateText({ installed: "17.7-1", candidate: "17.7-2", kind: "revision" })).toBe("17.7");
    expect(updateText({ installed: "1.0.0-beta.1", candidate: "1.0.0-beta.2", kind: "patch" })).toBe("1.0.0-beta.1 → 1.0.0-beta.2");
  });

  it("fills in what an older server leaves out", () => {
    expect(row("a")).toMatchObject({ held: false, quiet: false, previous: null, needs_migration: false, update_policy: "notify" });
    expect(normUpdates(null)).toEqual([]);
  });

  it("finds the services an update interrupts", () => {
    const service = (id: string, runtime: string, node: string, spec: object = {}) => ({ id, runtime, instances: [{ server_id: node }], spec }) as unknown as Service;
    const all = [service("c", "container", "n1"), service("u", "systemd", "n1", { dependencies: [{ package: "nginx" }] }), service("x", "container", "n2")];
    expect(servicesAffected(all, { server_id: "n1", package: "docker" }).map((s) => s.id)).toEqual(["c"]);
    expect(servicesAffected(all, { server_id: "n1", package: "nginx" }).map((s) => s.id)).toEqual(["u"]);
  });
});
