// Redesign page (design/plans/mockups/nodes.html): every machine running the
// agent, nested by cluster. Node groups are not built (placement stays
// tag-based), so the table nests by cluster only.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { AlertTriangle, ArrowDownToLine, ChevronRight, CircleCheck, Loader2, Network, Plus, Server, SquareTerminal, XCircle } from "lucide-react";
import { useState } from "react";

import { useAgentVersions } from "../api/agentUpdates";
import { nodeAddresses, useClusters, useLatestMetrics, useOnboardingNodes, useServers, useServices, useTagCounts } from "../api/hooks";
import { nodeInterfaces } from "../api/infra";
import { useTraffic } from "../api/traffic";
import { hasAllTags, nodeName, nodeTags, type OnboardingNode, type Server as Node } from "../api/types";
import type { NodesSearch } from "../app/router";
import { useCrumbs } from "../app/crumbs";
import { useTerminals } from "../app/terminals";
import { csv, toCsv } from "../lib/search";
import { ModeBadge, NetChip, nodeOs, nodeState, osFamily, Usage, usageOf } from "../components/infra/parts";
import { OnboardingDrawer, onboardingName, onboardingStatus } from "../components/OnboardingDrawer";
import { NodeTrafficCell } from "../components/Traffic";
import { ago, Select, time } from "../components/ui";
import { DataTable, type Column } from "../components/ui/datatable";
import { Card, FEmpty, Kpi, PageHead, StatusBadge } from "../components/ui/forge";

const UNASSIGNED = "Unassigned";

/** Every node, nested by cluster; `?cluster=`, `?tag=` and `?q=` live in the URL. */
export function Nodes() {
  useCrumbs([{ label: "Nodes" }]);
  const navigate = useNavigate();
  const search = useSearch({ from: "/nodes" });
  const patch = (p: Partial<NodesSearch>) => void navigate({ from: "/nodes", to: "/nodes", search: (s) => ({ ...s, ...p }), replace: true });
  const nodesQ = useServers();
  const clusters = useClusters().data ?? [];
  const metrics = useLatestMetrics().data;
  const services = useServices().data ?? [];
  const versions = useAgentVersions().data;
  const onboarding = useOnboardingNodes().data ?? [];
  const terminals = useTerminals();
  const tagCounts = useTagCounts("server").data ?? [];
  const traffic = useTraffic().data;
  const [openJoin, setOpenJoin] = useState<OnboardingNode>();

  const all = nodesQ.data ?? [];
  const cluster = search.cluster ?? "";
  const tags = csv(search.tag);
  const nodes = all.filter((n) => (!cluster || (cluster === "none" ? !n.cluster_id : n.cluster_id === cluster)) && (!tags.length || hasAllTags(nodeTags(n), tags)));
  const clusterOf = (n: Node) => clusters.find((c) => c.id === n.cluster_id);
  const sample = (n: Node) => (n.status === "online" && metrics && typeof metrics === "object" ? metrics[n.id] : undefined);
  const replicas = (n: Node) => services.reduce((a, s) => a + s.instances.filter((i) => i.server_id === n.id).length, 0);
  const outdated = new Set((versions?.nodes ?? []).filter((v) => v.outdated).map((v) => v.id));
  const listed = new Set(all.map((n) => n.id));
  const joining = onboarding.filter((o) => (o.active || o.status === "failed") && !(o.server_id && listed.has(o.server_id)) && (!cluster || o.cluster_id === cluster));
  const addHref = cluster && cluster !== "none" ? `/nodes/add?cluster=${encodeURIComponent(cluster)}` : "/nodes/add";

  const columns: Column<Node>[] = [
    {
      id: "node",
      header: "Node",
      sort: (n) => nodeName(n).toLowerCase(),
      cell: (n) => (
        <div className="row">
          <Server className="i faint" aria-hidden />
          <div className="grow">
            <div className="row">
              <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} className="nm trunc" title={nodeName(n)}>
                {nodeName(n)}
              </Link>
              {n.role === "control" && <span className="badge b-acc">control plane</span>}
            </div>
            <div className="xs faint mono trunc" title={nodeAddresses(n).join(", ") || undefined}>
              {nodeAddresses(n)[0] ?? n.hostname}
            </div>
          </div>
        </div>
      ),
    },
    { id: "status", header: "Status", sort: (n) => nodeState(n), cell: (n) => <StatusBadge status={nodeState(n)} /> },
    { id: "os", header: "OS", sort: (n) => nodeOs(n), cell: (n) => <span className="sm trunc" title={`${nodeOs(n)} · ${n.arch}`}>{nodeOs(n)}</span> },
    { id: "cpu", header: "CPU", width: "120px", sort: (n) => usageOf(sample(n)).cpu ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).cpu} /> },
    { id: "mem", header: "Memory", width: "120px", sort: (n) => usageOf(sample(n)).mem ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).mem} /> },
    { id: "disk", header: "Disk", width: "120px", sort: (n) => usageOf(sample(n)).disk ?? -1, cell: (n) => <Usage value={usageOf(sample(n)).disk} /> },
    {
      id: "networks",
      header: "Networks",
      cell: (n) => {
        const nets = [...new Set(nodeInterfaces(n).map((i) => i.cidr ?? i.address))];
        if (!nets.length) return <span className="faint">—</span>;
        return (
          <div className="row wrap" style={{ gap: 4 }}>
            {nets.slice(0, 2).map((c) => (
              <NetChip key={c} label={c} />
            ))}
            {nets.length > 2 && <span className="xs faint" title={nets.slice(2).join(", ")}>+{nets.length - 2}</span>}
          </div>
        );
      },
    },
    { id: "replicas", header: "Services", right: true, sort: (n) => replicas(n), cell: (n) => replicas(n) || <span className="faint">—</span> },
    {
      id: "agent",
      header: "Agent",
      sort: (n) => n.agent_version,
      cell: (n) => (
        <span className={`mono sm ${outdated.has(n.id) ? "t-warn" : ""}`} title={outdated.has(n.id) ? `Update available${versions?.target ? `: ${versions.target}` : ""}` : undefined}>
          {n.agent_version || "—"}
        </span>
      ),
    },
    {
      id: "traffic",
      header: "Traffic",
      label: "Traffic (edges ↓ in / ↑ out)",
      hidden: true,
      sort: (n) => (traffic?.nodes[n.id]?.to_bps ?? 0) + (traffic?.nodes[n.id]?.from_bps ?? 0),
      cell: (n) => <NodeTrafficCell flow={traffic?.nodes[n.id]} />,
    },
    { id: "tags", header: "Tags", hidden: true, cell: (n) => <span className="xs mono trunc">{nodeTags(n).join(", ") || "—"}</span> },
    {
      id: "seen",
      header: "Heartbeat",
      hidden: true,
      sort: (n) => -(n.last_seen_at ?? 0),
      cell: (n) => <span className="sm muted" title={n.last_seen_at ? time(n.last_seen_at) : undefined}>{n.last_seen_at ? ago(n.last_seen_at) : "—"}</span>,
    },
    {
      id: "actions",
      header: "",
      label: "Actions",
      right: true,
      width: "80px",
      cell: (n) => (
        <div className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
          <button
            type="button"
            className="btn sm ghost"
            aria-label={`Terminal on ${nodeName(n)}`}
            title={n.status === "online" ? "Open a terminal" : "The node is not online"}
            disabled={n.status !== "online"}
            onClick={() => terminals.open(n)}
          >
            <SquareTerminal className="i" />
          </button>
          <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} className="btn sm ghost" aria-label={`Open ${nodeName(n)}`}>
            <ChevronRight className="i" />
          </Link>
        </div>
      ),
    },
  ];

  const online = nodes.filter((n) => n.status === "online").length;
  const offline = nodes.filter((n) => n.status === "offline");
  const drained = nodes.filter((n) => n.drained).length;
  const updates = nodes.filter((n) => outdated.has(n.id)).length;

  return (
    <>
      <PageHead
        title="Nodes"
        sub="Machines running the Forge agent, nested by cluster. The control-plane node hosts Forge itself."
        info={
          <p>
            Every node runs the Forge agent. Services are placed on nodes by cluster and tags; <b>drain</b> a node to move its movable services away before maintenance.
          </p>
        }
        actions={
          <button type="button" className="btn pri" onClick={() => void navigate({ href: addHref })}>
            <Plus className="i" />
            Add node
          </button>
        }
      />
      <div className="grid g4 mb">
        <Kpi label="Online" icon={<CircleCheck className="i" />} value={nodesQ.isLoading ? "—" : online} sub={`of ${nodes.length} node${nodes.length === 1 ? "" : "s"}${drained ? ` · ${drained} drained` : ""}`} />
        <Kpi
          label="Offline"
          icon={<XCircle className="i" />}
          tone={offline.length ? "bad" : undefined}
          value={nodesQ.isLoading ? "—" : offline.length}
          sub={offline[0] ? `${nodeName(offline[0])} last seen ${offline[0].last_seen_at ? ago(offline[0].last_seen_at) : "never"}` : "all reporting"}
        />
        <Kpi label="Joining" icon={<Loader2 className="i" />} value={joining.length} sub={joining.length ? `${joining.filter((o) => o.status === "failed").length} failed` : "no installs running"} />
        <Kpi
          label="Agent updates"
          icon={<ArrowDownToLine className="i" />}
          tone={updates ? "warn" : undefined}
          value={versions ? updates : "—"}
          sub={versions?.target ? (updates ? <Link to="/admin/updates">{versions.target} available →</Link> : `all on ${versions.target}`) : undefined}
        />
      </div>

      {joining.length > 0 && (
        <Card title="Joining" icon={<span className="hd-ic"><Loader2 className="i" /></span>} aside={<span className="xs faint">Installs in progress or failed</span>} className="mb" flush>
          <table className="t dense">
            <tbody>
              {joining.map((o) => (
                <tr key={o.job_id ?? o.token_id ?? onboardingName(o)} className="click" tabIndex={0} onClick={() => setOpenJoin(o)} onKeyDown={(e) => e.key === "Enter" && setOpenJoin(o)}>
                  <td data-label="Node">
                    <span className="nm">{onboardingName(o)}</span> <span className="xs faint mono">{o.host ?? ""}</span>
                  </td>
                  <td data-label="Status">
                    <StatusBadge status={onboardingStatus(o) === "installing" ? "deploying" : onboardingStatus(o)} label={onboardingStatus(o)} />
                  </td>
                  <td data-label="Error" className="sm t-bad">
                    <span className="trunc" title={o.error ?? undefined}>{o.error ?? ""}</span>
                  </td>
                  <td data-label="Started" className="sm muted r">{o.created_at ? ago(o.created_at) : "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      )}

      <DataTable
        rows={nodes}
        rowKey={(n) => n.id}
        columns={columns}
        noun="nodes"
        storageKey="nodes"
        loading={nodesQ.isLoading}
        error={nodesQ.error}
        placeholder="Search name, address, OS, tag…"
        text={(n) => `${nodeName(n)} ${n.hostname} ${nodeAddresses(n).join(" ")} ${nodeOs(n)} ${n.arch} ${nodeTags(n).join(" ")} ${clusterOf(n)?.name ?? ""}`}
        initialQuery={search.q}
        onQueryChange={(q) => patch({ q: q || undefined })}
        quick={{ get: (n) => nodeState(n) }}
        facets={[
          { label: "OS", get: (n) => (osFamily(n.os) === "windows" ? "Windows" : osFamily(n.os) === "linux" ? "Linux" : osFamily(n.os)) },
          { label: "Role", get: (n) => (n.role === "control" ? "Control plane" : "Worker") },
          { label: "Agent", get: (n) => n.agent_version || "unknown" },
          ...(cluster ? [] : [{ label: "Cluster", get: (n: Node) => clusterOf(n)?.name ?? UNASSIGNED }]),
        ]}
        groupBy={[
          {
            label: "Cluster",
            get: (n) => clusterOf(n)?.name ?? `~${UNASSIGNED}`,
            render: (_k, rows) => {
              const c = rows[0] ? clusterOf(rows[0]) : undefined;
              return c ? (
                <>
                  <Network className="i" />
                  <span className="trunc">{c.name}</span>
                </>
              ) : (
                <>
                  <Network className="i faint" />
                  <span>{UNASSIGNED}</span>
                </>
              );
            },
            aside: (_k, rows) => {
              const c = rows[0] ? clusterOf(rows[0]) : undefined;
              const up = rows.filter((n) => n.status === "online").length;
              return (
                <>
                  {c && <ModeBadge mode={c.mode} />}
                  {up < rows.length ? <StatusBadge status="degraded" label={`${rows.length - up} not online`} /> : <span className="xs faint">all online</span>}
                </>
              );
            },
          },
        ]}
        onRow={(n) => void navigate({ to: "/nodes/$nodeId", params: { nodeId: n.id } })}
        tools={
          <>
          {(tagCounts.length > 0 || tags.length > 0) && (
            <div style={{ minWidth: 140 }}>
              <Select value={tags[0] ?? ""} onChange={(e) => patch({ tag: toCsv(e.target.value ? [e.target.value] : []) })} aria-label="Tag">
                <option value="">All tags</option>
                {tags.filter((t) => !tagCounts.some((c) => c.tag === t)).map((t) => (
                  <option key={t} value={t}>
                    {t}
                  </option>
                ))}
                {tagCounts.map((c) => (
                  <option key={c.tag} value={c.tag}>
                    {`${c.tag} (${c.count})`}
                  </option>
                ))}
              </Select>
            </div>
          )}
          <div style={{ minWidth: 170 }}>
            <Select value={cluster} onChange={(e) => patch({ cluster: e.target.value || undefined })} aria-label="Cluster">
              <option value="">All clusters</option>
              <option value="none">No cluster</option>
              {clusters.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </Select>
          </div>
          </>
        }
        empty={
          <FEmpty
            icon={<Server className="i" />}
            title={all.length ? "No nodes in this cluster" : "No nodes yet"}
            action={
              <button type="button" className="btn pri sm" onClick={() => void navigate({ href: addHref })}>
                <Plus className="i" />
                Add a node
              </button>
            }
          >
            Give Forge SSH access to a machine, or run the one-line installer on it.
          </FEmpty>
        }
      />
      {offline.length > 0 && (
        <p className="xs faint mt row">
          <AlertTriangle className="i" /> Offline nodes stay listed until you remove them from the node's Settings tab.
        </p>
      )}
      <OnboardingDrawer entry={openJoin && (joining.find((o) => (o.job_id ?? o.token_id) === (openJoin.job_id ?? openJoin.token_id)) ?? openJoin)} clusters={clusters} onOpenChange={(o) => !o && setOpenJoin(undefined)} />
    </>
  );
}
