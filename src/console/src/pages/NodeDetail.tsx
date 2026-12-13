// Redesign page (design/plans/mockups/node.html, node.md): one machine — its
// health, networks, what runs on it, and tools. Left out (no backend yet):
// reboot, suspend/resume of processes, the ports, sessions and startup views
// of the task manager, and core dumps.
import { Link, useNavigate, useParams, useSearch } from "@tanstack/react-router";
import { ArrowDownToLine, ArrowUpFromLine, Container, Cpu, Eye, FolderOpen, KeyRound, Layers, Loader2, Network, Package, Pencil, Settings, SquareTerminal } from "lucide-react";
import { useState } from "react";

import { nodeAddresses, useClusters, useDrainServer, useLatestMetrics, useMe, useServer } from "../api/hooks";
import { nodeFacts, nodeName, type Role, type Server } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import type { NodeTab } from "../app/router";
import { useTerminals } from "../app/terminals";
import { errorText, useToast } from "../app/toast";
import { AddAlertButton } from "../components/alerts/AddAlert";
import { Boundary } from "../components/Boundary";
import { DockerWorkspace } from "../components/docker/DockerWorkspace";
import { ModeBadge, nodeOs, nodeSpecs, nodeState } from "../components/infra/parts";
import { leaseOf, useClusterFabric } from "../components/IpTag";
import { NodeNetworks } from "../components/node/NodeNetworks";
import { RenameNodeDialog } from "../components/node/NodeDialogs";
import { NodeOverview } from "../components/node/NodeOverview";
import { NodeSettings } from "../components/node/NodeSettings";
import { NodeServices } from "../components/node/services/NodeServices";
import { NodePackages } from "../components/NodePackages";
import { PinToggle } from "../components/Pins";
import { ProcessPanel } from "../components/ProcessPanel";
import { TagEditor } from "../components/TagEditor";
import { Confirm, ErrorNote, Skeleton, ago, bytes, time } from "../components/ui";
import { Card, FEmpty, Hint, PageHead, StatusBadge, TabBar, type TabDef } from "../components/ui/forge";
import { Credentials } from "../components/vault/Credentials";
import { FileExplorer } from "./Files";

/** Roles that grant `server.manage`. The server enforces it; this only hides editors. */
const NODE_MANAGERS: Role[] = ["platform_admin", "workspace_admin", "operator"];

/** Old tab names that moved into Settings. */
const tabOf = (t: NodeTab | undefined): NodeTab => (t === "terminal" || t === "details" ? "settings" : (t ?? "overview"));

/** OS, kernel, arch, CPU, RAM, disk, agent and tags. */
function SystemCard({ node, canEdit }: { node: Server; canEdit: boolean }) {
  const f = nodeFacts(node);
  const live = useLatestMetrics().data;
  const specs = nodeSpecs(node, live && typeof live === "object" ? live[node.id] : undefined);
  const fabric = useClusterFabric(node.cluster_id).data;
  const v = (x: string | undefined) => x ?? <span className="faint">—</span>;
  return (
    <Card title="System" aside={<span className="xs faint" title={f.collected_at_ms ? time(f.collected_at_ms) : undefined}>{f.collected_at_ms ? `Facts from ${ago(f.collected_at_ms)}` : "No facts collected yet"}</span>}>
      <dl className="dl">
        <dt>OS</dt>
        <dd>{nodeOs(node)}</dd>
        <dt>Kernel</dt>
        <dd className="mono sm">{v(f.kernel)}</dd>
        <dt>Arch</dt>
        <dd className="mono sm">{f.arch ?? (node.arch || "—")}</dd>
        <dt>CPU / RAM</dt>
        <dd>{[specs.cpus && `${specs.cpus} vCPU`, specs.mem && bytes(specs.mem)].filter(Boolean).join(" · ") || "—"}</dd>
        <dt>Disk</dt>
        <dd>{specs.disk ? bytes(specs.disk) : "—"}</dd>
        <dt>Agent</dt>
        <dd className="mono sm">{f.agent_version ?? (node.agent_version || "—")}</dd>
        <dt>Addresses</dt>
        <dd className="mono sm">{nodeAddresses(node).join(", ") || "—"}</dd>
        <dt>Mesh IP</dt>
        <dd className="mono sm">{v(leaseOf(fabric, "node", node.id))}</dd>
        <dt>Tags</dt>
        <dd>
          <TagEditor kind="server" id={node.id} canEdit={canEdit} />
        </dd>
      </dl>
      {f.log_listener_blocked && (
        <div className="mt">
          <Hint tone="warn">Structured logs from containers can't reach this node's log listener: {f.log_listener_blocked}. Container stdout is still collected.</Hint>
        </div>
      )}
    </Card>
  );
}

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
  const tabs: TabDef<NodeTab>[] = [
    { id: "overview", label: "Overview", icon: <Eye className="i" /> },
    { id: "networks", label: "Networks", icon: <Network className="i" /> },
    { id: "services", label: "Services", icon: <Layers className="i" /> },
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
            <span title={n.last_seen_at ? time(n.last_seen_at) : undefined}>· heartbeat {n.last_seen_at ? ago(n.last_seen_at) : "never"}</span>
          </span>
        }
        actions={
          <>
            <PinToggle kind="node" id={n.id} label={nodeName(n)} sublabel={cluster?.name} />
            <AddAlertButton className="" prefill={{ place: "node", targets: { servers: [n.id] } }} title={`Create an alert rule for ${nodeName(n)}`} />
            <button type="button" className="btn" disabled={!online} title={online ? "Choose an account, then a terminal opens in the dock" : "The node is not online"} onClick={() => terminals.open(n)}>
              <SquareTerminal className="i" />
              Terminal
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
      <TabBar tabs={tabs} value={tab} onChange={setTab} label="Node sections" />
      <div className="mt">
        {tab === "overview" && (
          <Boundary label="the overview tab">
            <div className="col">
              <SystemCard node={n} canEdit={canManage} />
              <NodeOverview node={n} />
            </div>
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
            <Card title="Task manager" aside={<span className="xs faint">Live from the agent; refreshes only while this tab is open</span>}>
              <ProcessPanel serverId={n.id} online={online} canManage={canManage} />
            </Card>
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
          body="New placements skip this node. Container services without local data move to other nodes; services with volumes stay and raise the Service stranded alert."
          confirmLabel="Drain"
          busy={drain.isPending}
          onConfirm={() => setDrained(true)}
        />
      )}
    </>
  );
}
