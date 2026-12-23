import type { ProfileResponse, Site } from "../../api/ingress";
import type { Cluster } from "../../api/types";

/**
 * A cluster's Nginx edge group. `sites` holds its cluster-placed routes and,
 * after them, the node-placed routes whose nodes are this cluster's edges;
 * `pinned` maps those to the edges they are assigned to (they don't follow
 * the cluster to its other edges).
 */
export interface ClusterCtl {
  key: string;
  kind: "cluster";
  name: string;
  cluster: Cluster;
  profile?: ProfileResponse;
  loading: boolean;
  error: unknown;
  /** Edge server ids from the profile; empty without an ingress. */
  edges: string[];
  sites: Site[];
  /** Site id → the edges of this cluster it is pinned to by node placement. */
  pinned: Record<string, string[]>;
}

/**
 * Nginx on one node that is not an edge of any cluster's ingress: a node that
 * serves node-placed routes, or one with Nginx installed and no route yet (an
 * empty entry, so its first route can be added from the page).
 */
interface NodeCtl {
  key: string;
  kind: "node";
  name: string;
  nodeId: string;
  sites: Site[];
  /** The cluster the node is a member of, when that cluster has no ingress of its own. */
  memberOf?: { id: string; name: string };
}

/** One ingress controller: a cluster's Nginx edge group, or Nginx on a single node. */
export type Controller = ClusterCtl | NodeCtl;

/** The slice of a profile query the builder reads (a `useQueries` result fits). */
interface ProfileState {
  data?: ProfileResponse;
  isLoading?: boolean;
  error?: unknown;
}

/** The controllers of the Ingress page, split by how the rail groups them. */
interface Controllers {
  /** Every entry, rail order: clusters, single nodes, clusters without an ingress. */
  all: Controller[];
  /** Clusters with an ingress (or whose profile is still loading or failed to load). */
  clusters: ClusterCtl[];
  /** Nodes serving node-placed routes, or with Nginx installed, that are no cluster's edge. */
  nodes: NodeCtl[];
  /** Clusters whose profile loaded and has no ingress: not an Nginx installation yet. */
  unset: ClusterCtl[];
  /**
   * The `unset` clusters the rail lists. Left out: a cluster one of whose nodes
   * already serves routes as a single node, which would look like a second
   * ingress. It stays when it has routes of its own, or they would have no entry.
   */
  unsetShown: ClusterCtl[];
  /** Number of Nginx installations: `clusters.length + nodes.length`. */
  count: number;
}

const NODE_PREFIX = "node:";

const nodeKey = (id: string) => `${NODE_PREFIX}${id}`;

const nodeIdsOf = (s: Site): string[] => (s.config.placement.kind === "nodes" ? (Array.isArray(s.config.placement.server_ids) ? s.config.placement.server_ids : []) : []);

/**
 * Builds the controllers so each Nginx installation is counted once: a node
 * that is an edge of a cluster's ingress is part of that cluster's entry (its
 * node-placed routes are listed there, marked as pinned), and only other
 * nodes get a "single node" entry. `profiles[i]` belongs to `clusters[i]`.
 * `nginxNodes` are the nodes with Nginx installed: those that are no edge and
 * serve no route yet get an empty entry, once every profile has loaded (until
 * then an edge could not be told apart from a single node).
 */
export function buildControllers(clusters: Cluster[], profiles: (ProfileState | undefined)[], sites: Site[], host: (id: string) => string, nginxNodes: string[] = []): Controllers {
  const ctls: ClusterCtl[] = clusters.map((c, i) => {
    const p = profiles[i];
    const edges = (p?.data?.profile?.ingress?.edges ?? []).map((e) => e.server_id).filter(Boolean);

    return {
      key: c.id,
      kind: "cluster",
      name: c.name,
      cluster: c,
      profile: p?.data,
      loading: !!p?.isLoading,
      error: p?.error,
      edges,
      sites: sites.filter((s) => s.config.placement.kind === "cluster" && s.config.placement.cluster_id === c.id),
      pinned: {},
    };
  });

  // Which cluster each edge node belongs to; the first cluster wins if a node is an edge of two.
  const edgeOf = new Map<string, ClusterCtl>();

  for (const c of ctls) for (const e of c.edges) if (!edgeOf.has(e)) edgeOf.set(e, c);

  // Node-placed routes: on an edge, into that cluster's entry; elsewhere, into a single-node entry.
  const nodes = new Map<string, NodeCtl>();

  for (const s of sites) {
    for (const id of nodeIdsOf(s)) {
      const owner = edgeOf.get(id);

      if (owner) {
        const on = owner.pinned[s.id];

        if (on) {
          if (!on.includes(id)) on.push(id);
        } else {
          owner.pinned[s.id] = [id];
          owner.sites.push(s);
        }

        continue;
      }

      const n = nodes.get(id) ?? { key: nodeKey(id), kind: "node" as const, name: host(id), nodeId: id, sites: [] };

      if (!n.sites.includes(s)) n.sites.push(s);
      nodes.set(id, n);
    }
  }

  // Nginx installed, no route yet and no cluster's edge: an empty entry, so the first route can be added.
  const settled = clusters.every((_c, i) => !profiles[i]?.isLoading);

  if (settled) {
    for (const id of Array.isArray(nginxNodes) ? nginxNodes : []) {
      if (id && !edgeOf.has(id) && !nodes.has(id)) nodes.set(id, { key: nodeKey(id), kind: "node", name: host(id), nodeId: id, sites: [] });
    }
  }

  // A node of a cluster without an ingress: say which cluster it belongs to.
  for (const n of nodes.values()) {
    const member = ctls.find((c) => !c.edges.length && (c.profile?.members ?? []).some((m) => m.id === n.nodeId));

    if (member) n.memberOf = { id: member.cluster.id, name: member.name };
  }

  const unset = ctls.filter((c) => !c.loading && !c.error && !!c.profile && !c.profile.profile?.ingress);
  const withIngress = ctls.filter((c) => !unset.includes(c));
  const single = [...nodes.values()];

  const served = new Set(single.filter((n) => n.sites.length).map((n) => n.memberOf?.id));
  const unsetShown = unset.filter((c) => c.sites.length || !served.has(c.cluster.id));

  return { all: [...withIngress, ...single, ...unset], clusters: withIngress, nodes: single, unset, unsetShown, count: withIngress.length + single.length };
}

/** The entry a selection key opens, and the node whose pinned routes to show when the key named a merged node. */
interface Selection {
  ctl: Controller;
  /** Set when `node:<id>` named an edge now merged into its cluster's entry. */
  node?: string;
}

/**
 * Resolves a selection key (a cluster id or `node:<id>`, from the URL or the
 * saved preference). A `node:` key for an edge of a cluster's ingress opens
 * that cluster with the node as the route filter. Unknown keys give undefined.
 */
export function resolveSelection(ctls: Controller[], key: string | null | undefined): Selection | undefined {
  if (!key) return undefined;

  const direct = ctls.find((c) => c.key === key);

  if (direct) return { ctl: direct };

  if (!key.startsWith(NODE_PREFIX)) return undefined;

  const id = key.slice(NODE_PREFIX.length);
  const owner = ctls.find((c): c is ClusterCtl => c.kind === "cluster" && c.edges.includes(id));

  return owner ? { ctl: owner, node: id } : undefined;
}

/** The selection key that opens a cluster's entry filtered to one of its edges. */
export const edgeKey = nodeKey;

/** Routes of a cluster entry pinned to one edge. */
export const pinnedTo = (c: ClusterCtl, node: string): Site[] => c.sites.filter((s) => c.pinned[s.id]?.includes(node));
