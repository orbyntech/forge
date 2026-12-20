// The Nodes and Services tabs of a cluster (design/plans/mockups/
// cluster.html): nodes nested by node group (the `group:` tag), and the
// cluster's services in the shared services table.
import { Link, useNavigate } from "@tanstack/react-router";
import { Box, ChevronRight, Plus, Server, SquareTerminal, UserMinus } from "lucide-react";
import { useMemo, useState } from "react";

import { useWorkloads } from "../../api/explorer";
import { nodeAddresses, useAssignServer, useLatestMetrics } from "../../api/hooks";
import { nodeName, type Cluster, type Service, type Server as Node } from "../../api/types";
import { useDeploymentFeed, type FeedDeployment } from "../../api/workloads";
import { useTerminals } from "../../app/terminals";
import { errorText, useToast } from "../../app/toast";
import { NodeLink, nodeOs, nodeState, Usage, usageOf } from "../infra/parts";
import { Confirm, Select } from "../ui";
import { DataTable } from "../ui/datatable";
import { FEmpty, StatusBadge } from "../ui/forge";
import { ServicesTable } from "../workloads/bits";
import { NoNodes } from "./ClusterTopology";
import { GroupChip, groupSource, useNodeGroups, nodeLabels, replicasOn, sampleOf } from "./groups";

/** Members of a cluster, with Add existing node and Remove from cluster. */
export function ClusterNodes({ cluster, nodes, unassigned, services }: { cluster: Cluster; nodes: Node[]; unassigned: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  const assign = useAssignServer();
  const toast = useToast();
  const terminals = useTerminals();
  const navigate = useNavigate();
  const [adding, setAdding] = useState("");
  const [removing, setRemoving] = useState<Node>();
  const sample = (n: Node) => sampleOf(metrics, n);
  const count = (n: Node) => replicasOn(services, n.id).length;
  const here = (n: Node) => [...new Set(replicasOn(services, n.id).map((r) => r.service.name))];
  // Nodes in group order (ungrouped last), so the nested view follows the groups.
  const groups = useNodeGroups(nodes);
  const groupOf = (n: Node) => groups.find((g) => g.nodes.includes(n));
  const ordered = groups.flatMap((g) => g.nodes);
  const move = (n: Node, to: string | null, msg: string, done?: () => void) =>
    assign.mutate(
      { id: n.id, cluster_id: to, environment_id: to ? (n.environment_id ?? cluster.environment_id) : n.environment_id },
      {
        onSuccess: () => {
          toast(msg);
          done?.();
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <>
      <DataTable
        rows={ordered}
        rowKey={(n) => n.id}
        noun="nodes"
        storageKey="cluster-nodes"
        placeholder="Search name, IP, tag…"
        text={(n) => `${nodeName(n)} ${nodeAddresses(n).join(" ")} ${nodeOs(n)} ${(n.tags ?? []).join(" ")}`}
        quick={{ get: nodeState }}
        facets={[{ label: "Group", get: (n) => groupOf(n)?.name ?? "—" }]}
        groupBy={
          groups.length > 1
            ? [
                {
                  label: "Group",
                  get: (n) => groupOf(n)?.key ?? "ungrouped",
                  render: (_k, rs) => {
                    const g = rs[0] ? groupOf(rs[0]) : undefined;
                    return g ? <GroupChip group={g} /> : null;
                  },
                  aside: (_k, rs) => {
                    const g = rs[0] ? groupOf(rs[0]) : undefined;
                    return g ? <span className="xs faint">{groupSource(g)}</span> : null;
                  },
                },
              ]
            : undefined
        }
        onRow={(n) => void navigate({ to: "/nodes/$nodeId", params: { nodeId: n.id } })}
        empty={<NoNodes />}
        actions={
          unassigned.length > 0 && (
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault();
                const n = unassigned.find((x) => x.id === adding);
                if (n) move(n, cluster.id, `${nodeName(n)} added to ${cluster.name}`, () => setAdding(""));
              }}
            >
              <div style={{ minWidth: 180 }}>
                <Select value={adding} onChange={(e) => setAdding(e.target.value)} aria-label="Existing node">
                  <option value="">Add an existing node…</option>
                  {unassigned.map((n) => (
                    <option key={n.id} value={n.id}>
                      {nodeName(n)}
                    </option>
                  ))}
                </Select>
              </div>
              <button type="submit" className="btn sm" disabled={!adding || assign.isPending}>
                <Plus className="i" />
                Add
              </button>
            </form>
          )
        }
        columns={[
          {
            id: "node",
            header: "Node",
            sort: (n) => nodeName(n).toLowerCase(),
            cell: (n) => (
              <div className="row">
                <Server className="i faint" aria-hidden />
                <div className="grow">
                  <div className="row">
                    <NodeLink node={n} />
                    {n.role === "control" && <span className="badge b-acc">control plane</span>}
                  </div>
                  <div className="xs faint mono trunc">{nodeAddresses(n)[0] ?? n.hostname}</div>
                </div>
              </div>
            ),
          },
          { id: "status", header: "Status", sort: nodeState, cell: (n) => <StatusBadge status={nodeState(n)} /> },
          { id: "os", header: "OS", hidden: true, cell: (n) => <span className="sm trunc">{nodeOs(n)}</span> },
          { id: "cpu", header: "CPU", width: "120px", sort: (n) => usageOf(sample(n)).cpu ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).cpu} /> },
          { id: "mem", header: "Memory", width: "120px", sort: (n) => usageOf(sample(n)).mem ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).mem} /> },
          { id: "disk", header: "Disk", width: "120px", sort: (n) => usageOf(sample(n)).disk ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).disk} /> },
          {
            id: "tags",
            header: "Tags",
            cell: (n) =>
              nodeLabels(n).length ? (
                <span className="row wrap" style={{ gap: 4 }}>
                  {nodeLabels(n).map((t) => (
                    <span key={t} className="badge b-line mono trunc" style={{ maxWidth: 140 }} title={t}>
                      {t}
                    </span>
                  ))}
                </span>
              ) : (
                <span className="faint">—</span>
              ),
          },
          {
            id: "replicas",
            header: "Replicas",
            right: true,
            sort: count,
            cell: (n) =>
              count(n) ? (
                <span className="mono" title={here(n).join(", ")}>
                  {count(n)}
                </span>
              ) : (
                <span className="faint">—</span>
              ),
          },
          { id: "agent", header: "Agent", cell: (n) => <span className="mono sm">{n.agent_version || "—"}</span> },
          {
            id: "actions",
            header: "",
            label: "Actions",
            right: true,
            width: "110px",
            cell: (n) => (
              <div className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
                <button type="button" className="btn sm ghost" aria-label={`Terminal on ${nodeName(n)}`} title={n.status === "online" ? "Open a terminal" : "The node is not online"} disabled={n.status !== "online"} onClick={() => terminals.open(n)}>
                  <SquareTerminal className="i" />
                </button>
                <button
                  type="button"
                  className="btn sm ghost"
                  aria-label={`Remove ${nodeName(n)} from the cluster`}
                  title={n.cluster_id === cluster.id ? "Remove from cluster" : "The control-plane node takes part in every cluster"}
                  disabled={n.cluster_id !== cluster.id}
                  onClick={() => setRemoving(n)}
                >
                  <UserMinus className="i" />
                </button>
                <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} className="btn sm ghost" aria-label={`Open ${nodeName(n)}`}>
                  <ChevronRight className="i" />
                </Link>
              </div>
            ),
          },
        ]}
      />
      {removing && (
        <Confirm
          open
          onOpenChange={(o) => !o && setRemoving(undefined)}
          title={`Remove ${nodeName(removing)} from ${cluster.name}?`}
          body={
            <div className="col" style={{ gap: 6 }}>
              <p>The node stays enrolled and becomes unassigned. New placements in this cluster skip it.</p>
              {count(removing) > 0 && (
                <p className="t-warn">
                  {count(removing)} replica{count(removing) === 1 ? "" : "s"} run on it: {here(removing).join(", ")}.
                </p>
              )}
            </div>
          }
          confirmLabel="Remove"
          busy={assign.isPending}
          onConfirm={() => move(removing, null, `${nodeName(removing)} removed from ${cluster.name}`, () => setRemoving(undefined))}
        />
      )}
    </>
  );
}

/** Services of the cluster's environments, in the shared services table (Project › Environment). */
export function ClusterServices({ clusterId }: { clusterId: string }) {
  const w = useWorkloads();
  const feed = useDeploymentFeed({ limit: 200 });
  const rows = w.rows.filter((r) => r.env.clusterId === clusterId);

  // The feed is newest first, so the first row per service is its latest deploy.
  const deployed = useMemo(() => {
    const latest = new Map<string, FeedDeployment>();
    for (const d of feed.data ?? []) if (d.service_id && !latest.has(d.service_id)) latest.set(d.service_id, d);
    return { latest, error: feed.isError };
  }, [feed.data, feed.isError]);

  return (
    <ServicesTable
      rows={rows}
      deployed={deployed}
      storageKey="cluster-services"
      loading={w.isLoading}
      error={w.error}
      empty={
        <FEmpty icon={<Box className="i" />} title="No services in this cluster" action={<Link to="/services/new" search={{ cluster: clusterId }} className="btn sm pri">New service</Link>}>
          Services live in environments; an environment targets one cluster.
        </FEmpty>
      }
      actions={
        <Link to="/services/new" search={{ cluster: clusterId }} className="btn pri sm" title="New service">
          <Plus className="i" />
          <span className="hide-phone">New service</span>
        </Link>
      }
    />
  );
}
