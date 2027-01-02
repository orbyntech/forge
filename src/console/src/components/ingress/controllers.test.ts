import { describe, expect, it } from "vitest";

import type { Placement, ProfileResponse, Site } from "../../api/ingress";
import type { Cluster } from "../../api/types";
import { type ClusterCtl, buildControllers, pinnedTo, resolveSelection } from "./controllers";

const cluster = (id: string): Cluster => ({ id, workspace_id: "w", name: id, description: "", environment_id: null, created_at: 0 });

const site = (id: string, placement: Placement): Site => ({
  id,
  name: id,
  config: { spec: { domains: [`${id}.example.test`] } as unknown as Site["config"]["spec"], placement, edges: [], dns: null },
  edge_status: {},
  updated_at: 0,
});

const onNodes = (id: string, ...nodes: string[]) => site(id, { kind: "nodes", server_ids: nodes });
const onCluster = (id: string, c: string) => site(id, { kind: "cluster", cluster_id: c });

const profile = (edges: string[], members: string[] = edges): { data: ProfileResponse } => ({
  data: {
    profile: edges.length ? { ingress: { mode: "standalone", edges: edges.map((e) => ({ server_id: e, role: "primary" })) } as unknown as NonNullable<ProfileResponse["profile"]>["ingress"] } : { ingress: null },
    status: {},
    members: members.map((m) => ({ id: m, name: m, hostname: m, role: "control", status: "online", os: "linux", address: "192.0.2.1" })),
  },
});

const host = (id: string) => `host-${id}`;

describe("buildControllers", () => {
  it("counts a cluster whose only edge holds every route as one ingress", () => {
    const sites = [onNodes("s1", "A"), onNodes("s2", "A"), onNodes("s3", "A")];
    const r = buildControllers([cluster("c1")], [profile(["A"])], sites, host);

    expect(r.count).toBe(1);
    expect(r.nodes).toHaveLength(0);
    expect(r.all).toHaveLength(1);
    const c = r.clusters[0] as ClusterCtl;
    expect(c.sites.map((s) => s.id)).toEqual(["s1", "s2", "s3"]);
    expect(c.pinned).toEqual({ s1: ["A"], s2: ["A"], s3: ["A"] });
  });

  it("merges an edge's routes into a two-edge cluster and marks only those", () => {
    const sites = [onCluster("s1", "c1"), onNodes("s2", "A"), onCluster("s3", "c1")];
    const r = buildControllers([cluster("c1")], [profile(["A", "B"])], sites, host);

    expect(r.count).toBe(1);
    const c = r.clusters[0] as ClusterCtl;
    expect(c.sites.map((s) => s.id).sort()).toEqual(["s1", "s2", "s3"]);
    expect(c.pinned).toEqual({ s2: ["A"] });
    expect(pinnedTo(c, "A").map((s) => s.id)).toEqual(["s2"]);
    expect(pinnedTo(c, "B")).toEqual([]);
  });

  it("keeps a node outside any cluster ingress as a single node", () => {
    const sites = [onCluster("s1", "c1"), onNodes("s2", "Z"), onNodes("s3", "A", "Z")];
    const r = buildControllers([cluster("c1")], [profile(["A"])], sites, host);

    expect(r.count).toBe(2);
    expect(r.nodes.map((n) => n.key)).toEqual(["node:Z"]);
    expect(r.nodes[0]?.name).toBe("host-Z");
    expect(r.nodes[0]?.sites.map((s) => s.id)).toEqual(["s2", "s3"]);
    expect((r.clusters[0] as ClusterCtl).pinned).toEqual({ s3: ["A"] });
  });

  it("shows a cluster without an ingress as its node and lists the cluster apart", () => {
    const sites = [onNodes("s1", "A"), onNodes("s2", "A")];
    const r = buildControllers([cluster("c1")], [profile([], ["A"])], sites, host);

    expect(r.count).toBe(1);
    expect(r.clusters).toHaveLength(0);
    expect(r.nodes.map((n) => n.key)).toEqual(["node:A"]);
    expect(r.nodes[0]?.memberOf).toEqual({ id: "c1", name: "c1" });
    expect(r.unset.map((c) => c.key)).toEqual(["c1"]);
  });

  it("leaves a cluster out of the rail when one of its nodes serves routes", () => {
    const r = buildControllers([cluster("c1")], [profile([], ["A"])], [onNodes("s1", "A")], host);

    expect(r.unsetShown).toEqual([]);
    expect(r.unset.map((c) => c.key)).toEqual(["c1"]);
    expect(r.all.map((c) => c.key)).toEqual(["node:A", "c1"]);
    expect(r.count).toBe(1);
    expect(resolveSelection(r.all, "c1")?.ctl.key).toBe("c1");
  });

  it("keeps a cluster in the rail when its Nginx node has no routes", () => {
    const r = buildControllers([cluster("c1")], [profile([], ["N"])], [], host, ["N"]);

    expect(r.unsetShown.map((c) => c.key)).toEqual(["c1"]);
  });

  it("leaves out only the cluster whose node serves routes", () => {
    const r = buildControllers([cluster("c1"), cluster("c2")], [profile([], ["A"]), profile([], ["B"])], [onNodes("s1", "A")], host);

    expect(r.unsetShown.map((c) => c.key)).toEqual(["c2"]);
    expect(r.unset.map((c) => c.key)).toEqual(["c1", "c2"]);
  });

  it("keeps a served cluster in the rail when it has routes of its own", () => {
    const r = buildControllers([cluster("c1")], [profile([], ["A"])], [onNodes("s1", "A"), onCluster("s2", "c1")], host);

    expect(r.unsetShown.map((c) => c.key)).toEqual(["c1"]);
  });

  it("lists a node with Nginx and no route as an empty single node", () => {
    const r = buildControllers([cluster("c1")], [profile(["A"])], [onNodes("s1", "Z")], host, ["Z", "N"]);

    expect(r.nodes.map((n) => n.key)).toEqual(["node:Z", "node:N"]);
    expect(r.nodes[1]?.sites).toEqual([]);
    expect(r.nodes[1]?.name).toBe("host-N");
    expect(r.count).toBe(3);
  });

  it("counts Nginx on a cluster edge once, even with no route of its own", () => {
    const r = buildControllers([cluster("c1")], [profile(["A", "B"])], [], host, ["A", "B"]);

    expect(r.count).toBe(1);
    expect(r.nodes).toEqual([]);
    expect(resolveSelection(r.all, "node:A")?.ctl.key).toBe("c1");
  });

  it("names the cluster of an empty Nginx node whose cluster has no ingress", () => {
    const r = buildControllers([cluster("c1")], [profile([], ["N"])], [], host, ["N"]);

    expect(r.nodes.map((n) => n.key)).toEqual(["node:N"]);
    expect(r.nodes[0]?.memberOf).toEqual({ id: "c1", name: "c1" });
  });

  it("waits for every profile before adding empty Nginx nodes", () => {
    const r = buildControllers([cluster("c1")], [{ isLoading: true }], [], host, ["A"]);

    expect(r.nodes).toEqual([]);
  });

  it("copes with missing profiles and placements", () => {
    const broken = { ...onNodes("s1", "A"), config: { ...onNodes("s1", "A").config, placement: { kind: "nodes" } as unknown as Placement } };
    const r = buildControllers([cluster("c1"), cluster("c2")], [{ isLoading: true }], [broken], host);

    expect(r.clusters.map((c) => c.key)).toEqual(["c1", "c2"]);
    expect(r.nodes).toEqual([]);
  });
});

describe("resolveSelection", () => {
  const sites = [onCluster("s1", "c1"), onNodes("s2", "A"), onNodes("s3", "Z")];
  const r = buildControllers([cluster("c1")], [profile(["A", "B"])], sites, host);

  it("opens the cluster filtered to a merged edge for a node: key", () => {
    const sel = resolveSelection(r.all, "node:A");

    expect(sel?.ctl.key).toBe("c1");
    expect(sel?.node).toBe("A");
  });

  it("opens single nodes and clusters by their own key", () => {
    expect(resolveSelection(r.all, "node:Z")).toEqual({ ctl: r.nodes[0] });
    expect(resolveSelection(r.all, "c1")?.node).toBeUndefined();
  });

  it("gives undefined for unknown or empty keys", () => {
    expect(resolveSelection(r.all, "node:Q")).toBeUndefined();
    expect(resolveSelection(r.all, "nope")).toBeUndefined();
    expect(resolveSelection(r.all, null)).toBeUndefined();
  });
});
