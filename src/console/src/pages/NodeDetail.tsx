// Redesign page (design/plans/mockups/node.html, node.md): one machine — its
// health, networks, what runs on it, and tools. Left out (no backend yet):
// reboot, the System services tab, and the task manager parts the agent does
// not report (see TaskManager.tsx).
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { ArrowDownToLine, ArrowUpFromLine, ChevronDown, Container, Cpu, Eye, FolderOpen, KeyRound, Layers, Loader2, Monitor, Network, Package, Pencil, Settings, SquareTerminal, Terminal } from "lucide-react";
import { useState } from "react";

import { useWorkloads } from "../api/explorer";
import { nodeAddresses, useClusters, useDrainServer, useLatestMetrics, useMe, useServer } from "../api/hooks";
import { nodeName, type Role } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import type { NodeTab } from "../app/router";
import { useTerminals } from "../app/terminals";
import { errorText, useToast } from "../app/toast";
import { AddAlertButton } from "../components/alerts/AddAlert";
import { Boundary } from "../components/Boundary";
import { DockerWorkspace } from "../components/docker/DockerWorkspace";
import { ModeBadge, nodeOs, nodeState, osFamily } from "../components/infra/parts";
import { NodeNetworks } from "../components/node/NodeNetworks";
import { RenameNodeDialog } from "../components/node/NodeDialogs";
import { HostnameNotice } from "../components/node/HostnameNotice";
import { NodeOverview } from "../components/node/NodeOverview";
import { NodeSettings } from "../components/node/NodeSettings";
import { NodeGroupChip } from "../components/node/NodeSystem";
import { TaskManager } from "../components/node/taskmanager/TaskManager";
import { NodeServices } from "../components/node/services/NodeServices";
import { NodePackages } from "../components/NodePackages";
import { PinToggle } from "../components/Pins";
import { Confirm, ErrorNote, Skeleton, ago, time } from "../components/ui";
import { Card, FEmpty, Hint, PageHead, StatusBadge, TabBar, type TabDef } from "../components/ui/forge";
import { uptime } from "../lib/format";
import { Credentials } from "../components/vault/Credentials";
import { FileExplorer } from "./Files";

/** Roles that grant `server.manage`. The server enforces it; this only hides editors. */
const NODE_MANAGERS: Role[] = ["platform_admin", "workspace_admin", "operator"];

/** Old tab names that moved into Settings. */
const tabOf = (t: NodeTab | undefined): NodeTab => (t === "terminal" || t === "details" ? "settings" : (t ?? "overview"));

/** One node: header with terminal, drain and alert; tabs for the rest. */
export function NodeDetail() {
  const { nodeId } = useParams({ from: "/nodes/$nodeId" });
  const { tab: rawTab, root: rootParam, docker: dockerTab } = useSearch({ from: "/nodes/$nodeId" });
  const navigate = useNavigate();
  const node = useServer(nodeId);
  const clusters = useClusters().data ?? [];
  const terminals = useTerminals();
  const drain = useDrainServer();
  const toast = useToast();
  const [renaming, setRenaming] = useState(false);
  const [confirmDrain, setConfirmDrain] = useState(false);
  const bindings = useMe().data?.bindings;
  const roles = (Array.isArray(bindings) ? bindings : []).map((b) => b.role);
  const platformAdmin = roles.includes("platform_admin");
  const canManage = roles.some((r) => NODE_MANAGERS.includes(r));
  const latest = useLatestMetrics().data;
  const workloads = useWorkloads();
  const here = workloads.rows.filter((r) => r.s.placements.some((p) => p.serverId === nodeId)).map((r) => r.s.name);
  const n = node.data;
  const cluster = n ? clusters.find((c) => c.id === n.cluster_id) : undefined;
  useCrumbs([{ label: "Nodes", to: "/nodes" }, ...(cluster ? [{ label: cluster.name, to: `/clusters/${cluster.id}` }] : []), { label: n ? nodeName(n) : "Node" }]);

  if (!n) {
    if (node.error) return <ErrorNote error={node.error} />;
    if (node.isLoading) return <Skeleton rows={6} />;
    return (
      <Card>
        <FEmpty title="Node not found" action={<Link to="/nodes" className="btn sm">All nodes</Link>}>
          It may have been removed.
        </FEmpty>
      </Card>
    );
  }

  const tab = tabOf(rawTab);
  const setTab = (t: NodeTab) => void navigate({ to: "/nodes/$nodeId", params: { nodeId }, search: { tab: t === "overview" ? undefined : t }, replace: true });
  const online = n.status === "online";
  const sample = latest && typeof latest === "object" ? latest[n.id] : undefined;
  const up = online && typeof sample?.uptime === "number" && sample.uptime > 0 ? uptime(sample.uptime) : undefined;
  const OsIcon = osFamily(n.os) === "windows" ? Monitor : Terminal;
  const tabs: TabDef<NodeTab>[] = [
    { id: "overview", label: "Overview", icon: <Eye className="i" /> },
    { id: "networks", label: "Networks", icon: <Network className="i" /> },
    { id: "services", label: "Services", icon: <Layers className="i" />, count: here.length || undefined },
    { id: "containers", label: "Docker", icon: <Container className="i" /> },
    { id: "processes", label: "Task manager", icon: <Cpu className="i" /> },
    { id: "packages", label: "Packages", icon: <Package className="i" /> },
    { id: "files", label: "Files", icon: <FolderOpen className="i" /> },
    ...(platformAdmin ? [{ id: "credentials" as const, label: "Credentials", icon: <KeyRound className="i" /> }] : []),
    { id: "settings", label: "Settings", icon: <Settings className="i" /> },
  ];
  const setDrained = (drained: boolean) =>
    drain.mutate(
      { id: n.id, drained },
      {
        onSuccess: () => {
          toast(drained ? `${nodeName(n)} drained` : `${nodeName(n)} takes placements again`);
          setConfirmDrain(false);
        },
        onError: (e) => toast(errorText(e), "error"),
      },
    );

  return (
    <>
      <PageHead
        title={
          <span className="row wrap" style={{ gap: 8 }}>
            <OsIcon className="i faint" aria-label={osFamily(n.os) === "windows" ? "Windows" : "Linux"} />
            <span className="trunc" title={nodeName(n)}>
              {nodeName(n)}
            </span>
            <button type="button" className="btn sm ghost" aria-label="Rename node" onClick={() => setRenaming(true)}>
              <Pencil className="i" />
            </button>
            <StatusBadge status={nodeState(n)} />
            {n.role === "control" && <span className="badge b-acc">control plane</span>}
          </span>
        }
        sub={
          <span className="row wrap" style={{ gap: 6 }}>
            <span>{nodeOs(n)}</span>
            {nodeAddresses(n)[0] && <span className="mono">· {nodeAddresses(n)[0]}</span>}
            <span>·</span>
            {cluster ? (
              <>
                <Link to="/clusters/$clusterId" params={{ clusterId: cluster.id }}>
                  {cluster.name}
                </Link>
                <ModeBadge mode={cluster.mode} />
              </>
            ) : (
              <span className="faint">no cluster</span>
            )}
            <NodeGroupChip node={n} />
            {up ? <span title={n.last_seen_at ? `Heartbeat ${time(n.last_seen_at)}` : undefined}>· up {up}</span> : <span title={n.last_seen_at ? time(n.last_seen_at) : undefined}>· heartbeat {n.last_seen_at ? ago(n.last_seen_at) : "never"}</span>}
          </span>
        }
        actions={
          <>
            <PinToggle kind="node" id={n.id} label={nodeName(n)} sublabel={cluster?.name} />
            <AddAlertButton className="" prefill={{ place: "node", targets: { servers: [n.id] } }} title={`Create an alert rule for ${nodeName(n)}`} />
            <button type="button" className="btn" aria-haspopup="dialog" disabled={!online} title={online ? "Choose an account, then a terminal opens in the dock" : "The node is not online"} onClick={() => terminals.open(n)}>
              <SquareTerminal className="i" />
              Terminal
              <ChevronDown className="i" />
            </button>
            {n.drained ? (
              <button type="button" className="btn" disabled={drain.isPending} title="Take new placements on this node again" onClick={() => setDrained(false)}>
                {drain.isPending ? <Loader2 className="i animate-spin" /> : <ArrowUpFromLine className="i" />}
                Undrain
              </button>
            ) : (
              <button type="button" className="btn" disabled={n.status === "revoked"} title="Skip this node for placement and move its movable services" onClick={() => setConfirmDrain(true)}>
                <ArrowDownToLine className="i" />
                Drain
              </button>
            )}
          </>
        }
      />
      {n.drained && (
        <div className="mb">
          <Hint tone="warn">This node is drained: new placements skip it. Undrain it when maintenance is done.</Hint>
        </div>
      )}
      <HostnameNotice node={n} canManage={canManage} />
      <TabBar tabs={tabs} value={tab} onChange={setTab} label="Node sections" />
      <div className="mt">
        {tab === "overview" && (
          <Boundary label="the overview tab">
            <NodeOverview node={n} canEdit={canManage} />
          </Boundary>
        )}
        {tab === "networks" && (
          <Boundary label="the networks tab">
            <NodeNetworks node={n} />
          </Boundary>
        )}
        {tab === "services" && (
          <Boundary label="the services tab">
            <NodeServices node={n} />
          </Boundary>
        )}
        {tab === "containers" && (
          <Boundary label="the Docker tab">
            <DockerWorkspace
              node={n}
              tab={dockerTab ?? "containers"}
              onTab={(t) => void navigate({ to: "/nodes/$nodeId", params: { nodeId }, search: { tab: "containers", docker: t === "containers" ? undefined : t }, replace: true })}
            />
          </Boundary>
        )}
        {tab === "processes" && (
          <Boundary label="the task manager">
            <TaskManager node={n} canManage={canManage} />
          </Boundary>
        )}
        {tab === "packages" && (
          <Boundary label="the packages tab">
            <NodePackages node={n} />
          </Boundary>
        )}
        {tab === "files" && (
          <Boundary label="the files tab">
            <FileExplorer serverId={n.id} disabled={n.status === "revoked"} initialRoot={rootParam} />
          </Boundary>
        )}
        {tab === "credentials" && platformAdmin && (
          <Boundary label="the credentials tab">
            <Credentials linkFilter={{ kind: "node", id: n.id }} />
          </Boundary>
        )}
        {tab === "settings" && (
          <Boundary label="the settings tab">
            <NodeSettings node={n} canManage={canManage} onRemoved={() => void navigate({ to: "/nodes" })} />
          </Boundary>
        )}
      </div>

      <RenameNodeDialog node={n} open={renaming} onOpenChange={setRenaming} />
      {confirmDrain && (
        <Confirm
          open
          onOpenChange={setConfirmDrain}
          title={`Drain ${nodeName(n)}?`}
          body={
            <div className="col" style={{ gap: 8 }}>
              <p>New placements skip this node. Container services without local data move to other nodes; services with volumes stay and raise the Service stranded alert.</p>
              {here.length > 0 ? (
                <p>
                  Replicas here ({here.length}): <b>{here.slice(0, 8).join(", ")}</b>
                  {here.length > 8 ? ` and ${here.length - 8} more` : ""}.
                </p>
              ) : (
                <p className="muted">No service has a replica on this node.</p>
              )}
            </div>
          }
          confirmLabel="Drain"
          busy={drain.isPending}
          onConfirm={() => setDrained(true)}
        />
      )}
    </>
  );
}
