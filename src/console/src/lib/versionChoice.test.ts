import { describe, expect, it } from "vitest";

import { answeredSince, nextOffset, normImageVersions, normPackageVersions, refreshNote } from "../api/packageVersions";
import type { Installation } from "../api/types";
import { installedProblems, newestForAll, nodeProblems, preselect, type VersionChoice } from "./versionChoice";

const list = normPackageVersions({
  source: "node_repositories",
  channels: ["17", "16"],
  checked_at: 5,
  total: 9,
  nodes: [
    { server_id: "a", checked_at: 5 },
    { server_id: "b", checked_at: 5 },
    { server_id: "c", checked_at: null, error: "apt failed" },
    { server_id: "d", checked_at: null },
    { server_id: "w", unsupported: "PostgreSQL does not support windows" },
  ],
  versions: [
    { version: "18.0", channel: "18", line: "18", latest: true, nodes: ["a"] },
    { version: "17.7", channel: "17", line: "17", recommended: true, nodes: ["a"] },
    { version: "17.6", channel: "17", line: "17", nodes: ["a", "b"] },
    { version: "12.1", channel: "12", line: "12", end_of_life: true, nodes: ["a", "b", "d"] },
    null,
  ],
});
const exact = (v: string): VersionChoice => ({ kind: "exact", version: list.versions.find((x) => x.version === v)! });

describe("version choice", () => {
  it("starts on the recommended version, and on a channel without a list", () => {
    expect(preselect(list.versions, list.channels)).toMatchObject({ kind: "exact", version: { version: "17.7" }, auto: true });
    expect(preselect([], ["17", "16"])).toEqual({ kind: "channel", channel: "17", auto: true });
    expect(preselect([], [])).toBeUndefined();
  });

  it("says why a node cannot install an exact version", () => {
    expect(nodeProblems(exact("17.7"), list, ["a", "b", "c", "d", "w"])).toEqual([
      { server_id: "b", reason: "its package repositories do not offer 17.7" },
      { server_id: "c", reason: "its version list could not be read: apt failed" },
      { server_id: "d", reason: "its version list has not been read yet" },
      { server_id: "w", reason: "PostgreSQL does not support windows" },
    ]);
  });

  it("lets a channel and an image install without a list", () => {
    expect(nodeProblems({ kind: "channel", channel: "17" }, list, ["c", "d", "w"]).map((p) => p.server_id)).toEqual(["w"]);
    expect(nodeProblems(exact("17.7"), { ...list, source: "registry" }, ["b", "c"])).toEqual([]);
  });

  it("asks for a newer agent before an exact version, not before a channel", () => {
    const old = normPackageVersions({ nodes: [{ server_id: "a", checked_at: 5, exact: false }, { server_id: "b", checked_at: 5, exact: true }] });
    const want = [{ server_id: "a", reason: "Update the agent to install an exact version" }];
    expect(nodeProblems(exact("17.6"), old, ["a", "b"])).toEqual(want);
    expect(nodeProblems(exact("17.6"), { ...old, source: "registry" }, ["a", "b"])).toEqual(want);
    expect(nodeProblems({ kind: "channel", channel: "17" }, old, ["a", "b"])).toEqual([]);
    // A server that does not say counts as able.
    expect(list.nodes.every((n) => n.exact)).toBe(true);
  });

  it("sends a node with another version of the channel to Update", () => {
    const pkg = { id: "postgresql", name: "PostgreSQL" };
    const on = (server_id: string, installed: string, more: Partial<Installation> = {}) =>
      ({ server_id, package: pkg.id, version: "17", status: "installed", versions: { manager: "apt", package: "p", installed, candidate: "", running: "", checked_at: 0 }, ...more }) as Installation;
    const there = [
      on("a", "17.9-1.pgdg24.04+1"),
      on("b", "17.7-1.pgdg24.04+1"),
      on("c", "16.4-1", { version: "16" }),
      on("d", "", { versions: null }),
      on("e", "17.9-1", { status: "failed" }),
      on("f", "17.9-1", { package: "mysql" }),
    ];
    const ids = ["a", "b", "c", "d", "e", "f"];
    expect(installedProblems(exact("17.7"), "node_repositories", pkg, there, ids)).toEqual([{ server_id: "a", reason: "PostgreSQL 17.9 is installed there; update it instead" }]);
    expect(installedProblems(exact("17.7"), "node_repositories", pkg, there, ["b"])).toEqual([]);
    expect(installedProblems({ kind: "channel", channel: "17" }, "node_repositories", pkg, there, ids)).toEqual([]);
    // An image is compared by its whole tag.
    expect(installedProblems(exact("17.7"), "registry", pkg, [on("a", "17.7-alpine"), on("b", "17.7")], ids).map((p) => p.server_id)).toEqual(["a"]);
  });

  it("finds the newest supported version all nodes share", () => {
    expect(newestForAll(list.versions, ["a", "b"])?.version).toBe("17.6");
    expect(newestForAll(list.versions, ["a", "b", "d"])).toBeUndefined();
  });
});

describe("version lists", () => {
  it("reads anything as a complete list", () => {
    expect(normPackageVersions(null)).toMatchObject({ source: "node_repositories", checked_at: null, versions: [], nodes: [], total: 0 });
    expect(list.versions).toHaveLength(4);
  });

  it("keeps the plain flavour of an image", () => {
    expect(normImageVersions({ image: "postgres", tag: "17-alpine", variant: "alpine", variants: ["", "alpine"], versions: [{ version: "17.7-alpine" }] })).toMatchObject({ variants: ["", "alpine"], variant: "alpine", total: 1 });
    expect(normImageVersions({})).toMatchObject({ tag: null, variants: [], variant: "", versions: [] });
  });

  it("pages until everything is loaded", () => {
    expect(nextOffset(list, [list])).toBe(4);
    expect(nextOffset(list, [list, list, list])).toBeUndefined();
    expect(nextOffset({ ...list, versions: [] }, [list])).toBeUndefined();
  });

  it("counts a new time or another error as an answer", () => {
    const now = list.nodes.map((n) => (n.server_id === "a" ? { ...n, checked_at: 6 } : n.server_id === "d" ? { ...n, error: "timeout" } : n));
    expect(answeredSince(list.nodes, now)).toBe(2);
    expect(answeredSince(list.nodes, list.nodes)).toBe(0);
  });

  it("explains a refresh that did not read everything", () => {
    expect(refreshNote({ started: 1, fresh: 0, skipped: 0, waiting: 0 })).toBe("");
    expect(refreshNote({ started: 0, fresh: 2, skipped: 0, waiting: 0 })).toContain("5 minutes");
    expect(refreshNote({ started: 1, fresh: 0, skipped: 1, waiting: 0 })).toContain("1 node:");
  });
});
