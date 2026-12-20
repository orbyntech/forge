// Node groups for the cluster pages. Forge has no node-group objects: a node's
// group is its `group:<name>` tag (`forge nodes tags`), and nodes without one
// share one "Ungrouped" set. Used by the Topology, Node groups, Nodes,
// Scheduling and Networking tabs and the cluster cards.
import type { CSSProperties } from "react";

import { useServers, type MetricSample } from "../../api/hooks";
import { nodeTags, type Service, type Server as Node } from "../../api/types";

/** The tag key that names a node's group. */
const GROUP_KEY = "group";

/** One group of nodes. `ungrouped` is the set of nodes without a `group:` tag. */
export interface NodeGroup {
  key: string;
  name: string;
  ungrouped: boolean;
  nodes: Node[];
  /** CSS colour: by the name's place among every group in the fleet. */
  color: string;
}

/** A node's group from its first `group:<name>` tag; `undefined` without one. */
export function nodeGroup(n: Node): string | undefined {
  for (const t of nodeTags(n)) {
    const i = t.indexOf(":");
    if (i > 0 && t.slice(0, i).trim().toLowerCase() === GROUP_KEY) {
      const v = t.slice(i + 1).trim();
      if (v) return v;
    }
  }
  return undefined;
}

/** A node's tags other than its group tag (shown as labels). */
export const nodeLabels = (n: Node): string[] => nodeTags(n).filter((t) => !t.toLowerCase().startsWith(`${GROUP_KEY}:`));

const HUES = ["var(--color-accent)", "var(--color-warn)", "var(--color-teal)", "var(--color-violet)", "var(--color-ok)", "var(--color-accent-2)"];

/** Every group name in a node list, sorted: the palette order for `groupNodes`. */
export const groupPalette = (nodes: readonly Node[]) => [...new Set(nodes.map(nodeGroup).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));

/**
 * Groups in name order, the ungrouped set last (titled "Nodes" when no node
 * has a group). `palette` is every group name in the fleet, so a group keeps
 * its colour on every page.
 */
export function groupNodes(nodes: readonly Node[], palette: readonly string[] = groupPalette(nodes)): NodeGroup[] {
  const by = new Map<string, Node[]>();
  const rest: Node[] = [];
  for (const n of nodes) {
    const g = nodeGroup(n);
    if (!g) rest.push(n);
    else by.set(g, [...(by.get(g) ?? []), n]);
  }
  const color = (name: string) => {
    const i = palette.indexOf(name);
    return HUES[(i < 0 ? palette.length : i) % HUES.length]!;
  };
  const out: NodeGroup[] = [...by.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([name, ns]) => ({ key: `g:${name}`, name, ungrouped: false, nodes: ns, color: color(name) }));
  if (rest.length) out.push({ key: "ungrouped", name: out.length ? "Ungrouped" : "Nodes", ungrouped: true, nodes: rest, color: "var(--color-faint)" });

  return out;
}

/** `groupNodes` with the fleet's group names as the palette. */
export function useNodeGroups(nodes: readonly Node[]): NodeGroup[] {
  const all = useServers().data;
  return groupNodes(nodes, groupPalette(Array.isArray(all) ? all : nodes));
}

/** The `--c` custom property for a group's colour. */
export const groupStyle = (g: Pick<NodeGroup, "color">) => ({ ["--c" as string]: g.color }) as CSSProperties;

/** A group's chip (`.netchip`) in its colour. */
export function GroupChip({ group }: { group: Pick<NodeGroup, "name" | "ungrouped" | "color"> }) {
  return (
    <span className="netchip" style={groupStyle(group)} title={group.ungrouped ? "Nodes without a group: tag" : `Nodes tagged group:${group.name}`}>
      {group.name}
    </span>
  );
}

/** Where the group comes from, in place of the mockup's purpose line. */
export const groupSource = (g: NodeGroup) => (g.ungrouped ? "Nodes without a group: tag" : `Nodes tagged group:${g.name}`);

/** One replica of a service on a node: `api #2` is the second placement of `api`. */
interface Replica {
  service: Service;
  index: number;
  standby: boolean;
}

/** The service replicas placed on a node, in service-name order. */
export function replicasOn(services: readonly Service[], nodeId: string): Replica[] {
  const out: Replica[] = [];
  for (const s of services) {
    const list = Array.isArray(s.instances) ? s.instances : [];
    list.forEach((i, idx) => {
      if (i?.server_id === nodeId) out.push({ service: s, index: idx + 1, standby: i.role === "standby" });
    });
  }

  return out.sort((a, b) => a.service.name.localeCompare(b.service.name) || a.index - b.index);
}

/** A node's latest metrics sample, only while it is online. */
export function sampleOf(metrics: Record<string, MetricSample> | undefined, n: Node): MetricSample | undefined {
  return n.status === "online" && metrics && typeof metrics === "object" ? metrics[n.id] : undefined;
}
