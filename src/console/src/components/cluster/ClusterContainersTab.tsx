// A cluster's Containers tab, in the Docker page's table (design/plans/
// mockups/docker.html): every Docker container on the cluster's nodes, nested
// by node, with search, state pills, Managed and Node facets, and per-row
// logs, shell, restart and adopt. Each online node is asked for `info` (has
// Docker?) and then `list`; nodes without Docker or offline are summarized
// under the table, never an error.
import { Link } from "@tanstack/react-router";
import { Container, RefreshCw, Server } from "lucide-react";
import { useMemo } from "react";

import { useContainerLists, useDockerInfos } from "../../api/clusterContainers";
import { type ContainerResult, type ContainerSummary, useServers } from "../../api/hooks";
import { nodeName, type Server as Node } from "../../api/types";
import { errorText } from "../../app/toast";
import { ContainersTable, type NodeRow } from "../containers/ContainersTable";
import { NodeLink } from "../infra/parts";
import type { GroupLevel } from "../ui/datatable";
import { FEmpty, Hint } from "../ui/forge";
import { shortId } from "../../lib/shortId";

/** A container from an agent's list with every field defaulted. */
function normContainer(c: Partial<ContainerSummary> | null | undefined): ContainerSummary | null {
  if (!c || typeof c.id !== "string" || !c.id) return null;
  return {
    id: c.id,
    name: typeof c.name === "string" && c.name ? c.name : c.id.slice(0, 12),
    image: typeof c.image === "string" ? c.image : "",
    state: typeof c.state === "string" ? c.state : "unknown",
    status: typeof c.status === "string" ? c.status : "",
    created: typeof c.created === "number" ? c.created : 0,
    ports: Array.isArray(c.ports) ? c.ports.filter((p): p is string => typeof p === "string") : [],
    labels: c.labels && typeof c.labels === "object" ? c.labels : null,
  };
}

/** Every Docker container on the cluster's nodes, in one table nested by node. */
export function ClusterContainersTab({ clusterId }: { clusterId: string }) {
  const all = useServers();
  const nodes = useMemo(() => (all.data ?? []).filter((n) => n.cluster_id === clusterId || (n.role === "control" && n.status !== "revoked")), [all.data, clusterId]);
  const online = nodes.filter((n) => n.status === "online");
  const infos = useDockerInfos(online.map((n) => n.id));
  const docker = online.filter((_, i) => infos[i]?.data?.status === "succeeded");
  const lists = useContainerLists(docker.map((n) => n.id));

  const rows: NodeRow<ContainerSummary>[] = docker.flatMap((n, i) => {
    const r = lists[i]?.data as ContainerResult<ContainerSummary[]> | undefined;
    return (Array.isArray(r?.result) ? r.result : []).flatMap((c) => {
      const item = normContainer(c);
      return item ? [{ node: n.id, item }] : [];
    });
  });
  const nodeOf = (id: string) => nodes.find((n) => n.id === id);
  const loading = all.isLoading || infos.some((i) => i.isLoading) || lists.some((l) => l.isLoading);
  const fetching = infos.some((i) => i.isFetching) || lists.some((l) => l.isFetching);
  const noDocker = online.filter((_, i) => infos[i]?.data && infos[i].data?.status !== "succeeded");
  const offline = nodes.filter((n) => n.status !== "online");
  const errors = lists.flatMap((l, i) => {
    const node = docker[i];
    const e = l.error ?? (l.data?.status === "failed" ? l.data.error : undefined);
    return node && e ? [{ node, e }] : [];
  });

  const groups: GroupLevel<NodeRow<ContainerSummary>>[] = [
    {
      label: "Node",
      get: (r) => {
        const n = nodeOf(r.node);
        return n ? nodeName(n) : shortId(r.node);
      },
      render: (k) => (
        <>
          <Server className="i" />
          <span className="trunc">{k}</span>
        </>
      ),
      aside: (_k, rs) => <span className="xs faint">{`${rs.filter((r) => r.item.state === "running").length} of ${rs.length} running`}</span>,
    },
  ];

  const refresh = () => {
    for (const i of infos) void i.refetch();
    for (const l of lists) void l.refetch();
  };

  return (
    <div className="col">
      {errors.length > 0 && (
        <Hint tone="warn">
          Could not list:{" "}
          {errors.map(({ node, e }, i) => (
            <span key={node.id}>
              {i > 0 && " · "}
              <NodeLink node={node} className="" />
              <span className="faint"> ({typeof e === "string" ? e : errorText(e)})</span>
            </span>
          ))}
        </Hint>
      )}
      <ContainersTable
        rows={rows}
        groups={groups}
        nodeOf={nodeOf}
        loading={loading && rows.length === 0}
        error={all.error}
        storageKey="cluster-containers"
        byNode
        actions={
          <button type="button" className="btn sm ghost" onClick={refresh} aria-label="Refresh" title="Refresh">
            <RefreshCw className={`i ${fetching ? "animate-spin" : ""}`} />
          </button>
        }
        empty={
          docker.length === 0 ? (
            <FEmpty icon={<Container className="i" />} title="No node in this cluster has Docker" action={<Link to="/app-store" className="btn sm pri">Open the App Store</Link>}>
              Install Docker Engine on a node of this cluster to run containers.
            </FEmpty>
          ) : (
            <FEmpty icon={<Container className="i" />} title="No containers" action={<Link to="/services/new" className="btn sm pri">New service</Link>}>
              Deploy a container service or a stack to one of this cluster's environments.
            </FEmpty>
          )
        }
      />
      {(noDocker.length > 0 || offline.length > 0) && (
        <div className="row wrap xs faint" style={{ gap: "4px 14px" }}>
          {noDocker.length > 0 && <NodeList label="No Docker" nodes={noDocker} />}
          {offline.length > 0 && <NodeList label="Offline" nodes={offline} />}
        </div>
      )}
    </div>
  );
}

function NodeList({ label, nodes }: { label: string; nodes: Node[] }) {
  return (
    <span className="row wrap" style={{ gap: 6 }}>
      {label}:
      {nodes.map((n) => (
        <NodeLink key={n.id} node={n} className="muted" />
      ))}
    </span>
  );
}
