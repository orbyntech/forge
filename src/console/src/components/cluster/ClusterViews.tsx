// The Topology, Nodes and Services tabs of a cluster (design/plans/mockups/
// cluster.html). Node groups are not built, so topology is one box per node
// with the service instances on it.
import { Link, useNavigate } from "@tanstack/react-router";
import { Box, ChevronRight, Cog, Layers, Plus, Server, SquareTerminal, UserMinus } from "lucide-react";
import { useState } from "react";

import { nodeAddresses, useAllEnvironments, useAssignServer, useLatestMetrics } from "../../api/hooks";
import { nodeName, type Cluster, type Service, type Server as Node } from "../../api/types";
import { useTerminals } from "../../app/terminals";
import { errorText, useToast } from "../../app/toast";
import { EnvLink, NodeLink, nodeOs, nodeState, Usage, usageOf } from "../infra/parts";
import { Confirm, Select } from "../ui";
import { DataTable } from "../ui/datatable";
import { Card, FEmpty, StatusBadge } from "../ui/forge";

const RUNTIME: Record<string, string> = { container: "container", systemd: "daemon", "compose-service": "stack part" };

/** One word for a service from its instances: failed beats deploying beats running. */
function serviceStatus(s: Service): string {
  const st = s.instances.map((i) => i.status.toLowerCase());
  if (!st.length) return "not placed";
  if (st.some((x) => x === "failed" || x === "error")) return "failed";
  if (st.some((x) => x.endsWith("ing") && x !== "running")) return "deploying";
  if (st.every((x) => x === "running")) return "running";
  return st[0] ?? "unknown";
}

/** Each node as a box with its CPU and the service instances placed on it. */
export function ClusterTopology({ nodes, services }: { nodes: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  if (!nodes.length) return <NoNodes />;
  return (
    <div className="topo">
      {nodes.map((n) => {
        const here = services.filter((s) => s.instances.some((i) => i.server_id === n.id));
        const m = n.status === "online" && metrics && typeof metrics === "object" ? metrics[n.id] : undefined;
        return (
          <div key={n.id} className="nodebox">
            <div className="row">
              <Server className="i faint" aria-hidden />
              <NodeLink node={n} className="grow" />
              <StatusBadge status={nodeState(n)} />
            </div>
            <div className="mt">
              <Usage value={usageOf(m).cpu} title="CPU" />
            </div>
            {here.map((s) => (
              <Link key={s.id} to="/services/$serviceId" params={{ serviceId: s.id }} className="task" title={`${s.name} · ${RUNTIME[s.runtime] ?? s.runtime}`}>
                {s.runtime === "systemd" ? <Cog className="i" /> : <Box className="i" />}
                <span className="grow trunc">{s.name}</span>
                <span className="xs faint">{s.instances.find((i) => i.server_id === n.id)?.role === "standby" ? "standby" : ""}</span>
              </Link>
            ))}
            {!here.length && <div className="xs faint mt">no services here</div>}
          </div>
        );
      })}
    </div>
  );
}

function NoNodes() {
  return (
    <Card>
      <FEmpty icon={<Server className="i" />} title="No nodes in this cluster" action={<Link to="/nodes/add" className="btn sm pri">Add a node</Link>}>
        Add an existing node from the Nodes tab, or onboard a new one.
      </FEmpty>
    </Card>
  );
}

/** Members of a cluster, with Add existing node and Remove from cluster. */
export function ClusterNodes({ cluster, nodes, unassigned, services }: { cluster: Cluster; nodes: Node[]; unassigned: Node[]; services: Service[] }) {
  const metrics = useLatestMetrics().data;
  const assign = useAssignServer();
  const toast = useToast();
  const terminals = useTerminals();
  const navigate = useNavigate();
  const [adding, setAdding] = useState("");
  const [removing, setRemoving] = useState<Node>();
  const sample = (n: Node) => (n.status === "online" && metrics && typeof metrics === "object" ? metrics[n.id] : undefined);
  const count = (n: Node) => services.filter((s) => s.instances.some((i) => i.server_id === n.id)).length;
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
        rows={nodes}
        rowKey={(n) => n.id}
        noun="nodes"
        storageKey="cluster-nodes"
        text={(n) => `${nodeName(n)} ${nodeAddresses(n).join(" ")} ${nodeOs(n)}`}
        quick={{ get: nodeState }}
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
          { id: "os", header: "OS", cell: (n) => <span className="sm trunc">{nodeOs(n)}</span> },
          { id: "cpu", header: "CPU", width: "120px", sort: (n) => usageOf(sample(n)).cpu ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).cpu} /> },
          { id: "mem", header: "Memory", width: "120px", sort: (n) => usageOf(sample(n)).mem ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).mem} /> },
          { id: "disk", header: "Disk", width: "120px", hidden: true, cell: (n) => <Usage value={usageOf(sample(n)).disk} /> },
          { id: "services", header: "Services", right: true, sort: count, cell: (n) => count(n) || <span className="faint">—</span> },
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
                  {count(removing)} service{count(removing) === 1 ? "" : "s"} run on it: {services.filter((s) => s.instances.some((i) => i.server_id === removing.id)).map((s) => s.name).join(", ")}.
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

/** Services of the cluster's environments. */
export function ClusterServices({ services, nodes, loading, error }: { services: Service[]; nodes: Node[]; loading: boolean; error: unknown }) {
  const envs = useAllEnvironments().data ?? [];
  const navigate = useNavigate();
  const envOf = (s: Service) => envs.find((e) => e.id === s.environment_id);
  return (
    <DataTable
      rows={services}
      rowKey={(s) => s.id}
      noun="services"
      storageKey="cluster-services"
      loading={loading}
      error={error}
      text={(s) => `${s.name} ${envOf(s)?.name ?? ""}`}
      quick={{ get: serviceStatus }}
      facets={[
        { label: "Environment", get: (s) => envOf(s)?.name ?? "—" },
        { label: "Type", get: (s) => RUNTIME[s.runtime] ?? s.runtime },
      ]}
      groupBy={[{ label: "Environment", get: (s) => envOf(s)?.name ?? "—", render: (k) => (<><Layers className="i" /><span className="trunc">{k}</span></>) }]}
      onRow={(s) => void navigate({ to: "/services/$serviceId", params: { serviceId: s.id } })}
      empty={
        <FEmpty icon={<Box className="i" />} title="No services in this cluster" action={<Link to="/services/new" className="btn sm pri">New service</Link>}>
          Services live in environments; an environment targets one cluster.
        </FEmpty>
      }
      columns={[
        {
          id: "name",
          header: "Service",
          sort: (s) => s.name.toLowerCase(),
          cell: (s) => (
            <Link to="/services/$serviceId" params={{ serviceId: s.id }} className="nm trunc" title={s.name}>
              {s.name}
            </Link>
          ),
        },
        { id: "env", header: "Environment", cell: (s) => (envOf(s) ? <EnvLink env={envOf(s)!} className="muted" /> : <span className="faint">—</span>) },
        { id: "type", header: "Type", sort: (s) => s.runtime, cell: (s) => <span className="badge b-line">{RUNTIME[s.runtime] ?? s.runtime}</span> },
        { id: "status", header: "Status", sort: serviceStatus, cell: (s) => <StatusBadge status={serviceStatus(s)} /> },
        {
          id: "nodes",
          header: "Nodes",
          cell: (s) =>
            s.instances.length ? (
              <div className="row wrap" style={{ gap: 4 }}>
                {s.instances.map((i) => (
                  <NodeLink key={i.server_id} node={nodes.find((n) => n.id === i.server_id)} id={i.server_id} className="badge b-line" />
                ))}
              </div>
            ) : (
              <span className="faint">—</span>
            ),
        },
      ]}
    />
  );
}
