// Redesign page (design/plans/mockups/docker.html): containers, images,
// volumes and networks on every Docker node, nested by node. Containers come
// from the server's fleet fan-out (`GET /docker/containers`); the other tabs
// read each node. Volume backups are not built.
import { Link } from "@tanstack/react-router";
import { Box, Container, HardDrive, Image, Loader2, Network, Server, Trash2 } from "lucide-react";
import { useState } from "react";

import { isDockerUnavailable, isMissingEndpoint, useDockerAcross, useDockerOp, type DockerImage, type DockerNetwork, type DockerVolume, type NodeList } from "../api/dockerResources";
import { useClusters, useServers, type ContainerSummary } from "../api/hooks";
import { useFleetContainers } from "../api/infra";
import { nodeName } from "../api/types";
import { useCrumbs } from "../app/crumbs";
import { errorText, useToast } from "../app/toast";
import { ContainersTable, type NodeRow } from "../components/containers/ContainersTable";
import { NodeLink } from "../components/infra/parts";
import { Confirm, Select, ago, bytes, time } from "../components/ui";
import { DataTable, type GroupLevel } from "../components/ui/datatable";
import { Card, FEmpty, Hint, PageHead, TabBar } from "../components/ui/forge";
import { shortId } from "../lib/shortId";

type Tab = "containers" | "images" | "volumes" | "networks";
type Row<T> = NodeRow<T>;

/** Containers, images, volumes and networks across nodes. */
export function Docker() {
  useCrumbs([{ label: "Docker" }]);
  const clusters = useClusters().data ?? [];
  const servers = useServers().data ?? [];
  const [cluster, setCluster] = useState("");
  const [node, setNode] = useState("");
  const [tab, setTab] = useState<Tab>("containers");
  const fleet = useFleetContainers(cluster || undefined, node || undefined);

  // Under a cluster only its members: the server's ?cluster= filter leaves out
  // nodes outside it (the control node too), so offering them would show nothing.
  const pickable = servers.filter((n) => n.status !== "revoked" && (!cluster || n.cluster_id === cluster));
  const inScope = pickable.filter((n) => !node || n.id === node);
  // Docker nodes: those the fan-out answered for, else every online node in scope.
  const dockerIds = fleet.data?.supported ? fleet.data.nodes.filter((n) => n.ok).map((n) => n.node_id) : inScope.filter((n) => n.status === "online").map((n) => n.id);
  const nodeOf = (id: string) => servers.find((n) => n.id === id);
  const nameOf = (id: string) => {
    const n = nodeOf(id);
    return n ? nodeName(n) : (fleet.data?.nodes.find((x) => x.node_id === id)?.node_name ?? shortId(id));
  };
  const byNode = <T,>(): GroupLevel<Row<T>>[] =>
    node
      ? []
      : [
          {
            label: "Node",
            get: (r) => nameOf(r.node),
            render: (k) => (
              <>
                <Server className="i" />
                <span className="trunc">{k}</span>
              </>
            ),
            aside: (_k, rows) => {
              const c = clusters.find((x) => x.id === nodeOf(rows[0]?.node ?? "")?.cluster_id);
              return c ? <span className="xs faint">{c.name}</span> : null;
            },
          },
        ];
  const groups = <T,>() => (node ? undefined : byNode<T>());

  const containers: Row<ContainerSummary>[] = (fleet.data?.nodes ?? []).flatMap((n) => n.containers.map((item) => ({ node: n.node_id, item })));
  const unreachable = (fleet.data?.nodes ?? []).filter((n) => !n.ok);

  return (
    <>
      <PageHead
        title="Docker"
        sub="Containers, images, volumes and networks on every Docker node, nested by node. Forge runs the docker CLI through each agent."
        info={<p>Forge reads Docker through each node's agent and its root helper; no Docker API port is opened. Unmanaged containers can be adopted as Forge services without a restart.</p>}
        actions={
          <div className="row wrap">
            <div style={{ minWidth: 160 }}>
              <Select
                aria-label="Cluster"
                value={cluster}
                onChange={(e) => {
                  setCluster(e.target.value);
                  setNode("");
                }}
              >
                <option value="">All clusters</option>
                {clusters.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </Select>
            </div>
            <div style={{ minWidth: 160 }}>
              <Select aria-label="Node" value={node} onChange={(e) => setNode(e.target.value)}>
                <option value="">All nodes</option>
                {pickable.map((n) => (
                  <option key={n.id} value={n.id}>
                    {nodeName(n)}
                  </option>
                ))}
              </Select>
            </div>
          </div>
        }
      />
      <TabBar
        tabs={[
          { id: "containers", label: "Containers", icon: <Box className="i" />, count: fleet.data?.supported ? containers.length : undefined },
          { id: "images", label: "Images", icon: <Image className="i" /> },
          { id: "volumes", label: "Volumes", icon: <HardDrive className="i" /> },
          { id: "networks", label: "Networks", icon: <Network className="i" /> },
        ]}
        value={tab}
        onChange={setTab}
        label="Docker objects"
      />
      <div className="mt col">
        {tab === "containers" &&
          (fleet.data && !fleet.data.supported ? (
            <Card>
              <FEmpty icon={<Container className="i" />} title="This server can't list containers across nodes yet">
                Update Forge, or open a node's Docker tab:{" "}
                {inScope.slice(0, 8).map((n, i) => (
                  <span key={n.id}>
                    {i > 0 && ", "}
                    <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} search={{ tab: "containers" }}>
                      {nodeName(n)}
                    </Link>
                  </span>
                ))}
              </FEmpty>
            </Card>
          ) : (
            <>
              {unreachable.length > 0 && (
                <Hint tone="warn">
                  Not reachable:{" "}
                  {unreachable.map((n, i) => (
                    <span key={n.node_id}>
                      {i > 0 && " · "}
                      <NodeLink id={n.node_id} label={n.node_name} className="" />
                      {n.error && <span className="faint"> ({n.error})</span>}
                    </span>
                  ))}
                </Hint>
              )}
              <ContainersTable rows={containers} groups={groups<ContainerSummary>()} nodeOf={nodeOf} loading={fleet.isLoading} error={fleet.error} />
            </>
          ))}
        {tab === "images" && <ImagesTab ids={dockerIds} groups={groups<DockerImage>()} />}
        {tab === "volumes" && <VolumesTab ids={dockerIds} groups={groups<DockerVolume>()} />}
        {tab === "networks" && <NetworksTab ids={dockerIds} groups={groups<DockerNetwork>()} />}
      </div>
    </>
  );
}

/** Rows of every node's list, plus the nodes that failed for a reason other than "no Docker". */
function flatten<T>(lists: NodeList<T>[]) {
  return {
    rows: lists.flatMap((l) => l.rows.map((item) => ({ node: l.server, item }))),
    loading: lists.some((l) => l.loading) && lists.every((l) => !l.rows.length),
    failed: lists.filter((l) => l.error && !isDockerUnavailable(l.error) && !isMissingEndpoint(l.error)),
  };
}

function Failed({ lists }: { lists: NodeList<unknown>[] }) {
  if (!lists.length) return null;
  return (
    <Hint tone="warn">
      Could not read:{" "}
      {lists.map((l, i) => (
        <span key={l.server}>
          {i > 0 && " · "}
          <NodeLink id={l.server} className="" />
          <span className="faint"> ({errorText(l.error)})</span>
        </span>
      ))}
    </Hint>
  );
}

function ImagesTab({ ids, groups }: { ids: string[]; groups?: GroupLevel<Row<DockerImage>>[] }) {
  const lists = useDockerAcross("images", ids);
  const { rows, loading, failed } = flatten(lists);
  const inUse = (i: DockerImage) => (i.containers ?? 0) > 0 || i.used_by.length > 0;
  const usage = (i: DockerImage) => (i.dangling ? "dangling" : inUse(i) ? "in use" : "unused");
  return (
    <>
      <Failed lists={failed} />
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.node}:${r.item.full_id || r.item.id}`}
        noun="images"
        storageKey="docker-images"
        loading={loading}
        text={(r) => `${r.item.tags.join(" ")} ${r.item.id}`}
        quick={{ get: (r) => usage(r.item), tone: (v) => (v === "in use" ? "ok" : v === "dangling" ? "warn" : "") }}
        groupBy={groups}
        empty={<FEmpty icon={<Image className="i" />} title="No images">No Docker images on these nodes.</FEmpty>}
        columns={[
          { id: "repo", header: "Repository : tag", sort: (r) => r.item.tags[0] ?? "", cell: (r) => <span className="mono nm trunc" title={r.item.tags.join(", ")}>{r.item.tags[0] ?? "<none>"}</span> },
          { id: "id", header: "ID", cell: (r) => <span className="mono xs faint">{r.item.id}</span> },
          { id: "size", header: "Size", right: true, sort: (r) => r.item.size ?? 0, cell: (r) => (r.item.size !== undefined ? bytes(r.item.size) : "—") },
          { id: "created", header: "Created", sort: (r) => -(r.item.created ?? 0), cell: (r) => (r.item.created ? <span className="sm muted" title={time(r.item.created)}>{ago(r.item.created)}</span> : "—") },
          { id: "used", header: "Used by", cell: (r) => (inUse(r.item) ? <span className="sm trunc" title={r.item.used_by.join(", ")}>{r.item.used_by.join(", ") || `${r.item.containers} container(s)`}</span> : <span className="faint">—</span>) },
          { id: "actions", header: "", label: "Actions", right: true, cell: (r) => (inUse(r.item) ? <span className="badge b-ok">in use</span> : <RemoveImage row={r} />) },
        ]}
      />
    </>
  );
}

function RemoveImage({ row }: { row: Row<DockerImage> }) {
  const op = useDockerOp(row.node);
  const toast = useToast();
  const [confirm, setConfirm] = useState(false);
  const name = row.item.tags[0] ?? row.item.id;
  return (
    <>
      <button type="button" className="btn sm ghost danger" aria-label={`Remove ${name}`} title="Remove image" disabled={op.isPending} onClick={() => setConfirm(true)}>
        {op.isPending ? <Loader2 className="i animate-spin" /> : <Trash2 className="i" />}
      </button>
      {confirm && (
        <Confirm
          open
          onOpenChange={setConfirm}
          title={`Remove ${name}?`}
          body="No container uses it. It is pulled again the next time a service needs it."
          confirmLabel="Remove"
          busy={op.isPending}
          onConfirm={() =>
            op.mutate(
              { op: "image_remove", id: row.item.full_id || row.item.id, force: false },
              {
                onSuccess: () => {
                  setConfirm(false);
                  toast(`Removed ${name}`);
                },
                onError: (e) => toast(errorText(e), "error"),
              },
            )
          }
        />
      )}
    </>
  );
}

function VolumesTab({ ids, groups }: { ids: string[]; groups?: GroupLevel<Row<DockerVolume>>[] }) {
  const { rows, loading, failed } = flatten(useDockerAcross("volumes", ids));
  return (
    <>
      <Failed lists={failed} />
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.node}:${r.item.name}`}
        noun="volumes"
        storageKey="docker-volumes"
        loading={loading}
        text={(r) => r.item.name}
        quick={{ get: (r) => (r.item.used_by.length ? "attached" : "orphan"), tone: (v) => (v === "attached" ? "ok" : "warn") }}
        facets={[
          { label: "Driver", get: (r) => r.item.driver },
          { label: "Managed", get: (r) => (r.item.managed ? "Forge" : "Unmanaged") },
        ]}
        groupBy={groups}
        empty={<FEmpty icon={<HardDrive className="i" />} title="No volumes">No Docker volumes on these nodes.</FEmpty>}
        columns={[
          { id: "name", header: "Name", sort: (r) => r.item.name, cell: (r) => <span className="mono nm trunc" title={r.item.name}>{r.item.name}</span> },
          { id: "driver", header: "Driver", cell: (r) => r.item.driver },
          { id: "used", header: "Used by", cell: (r) => (r.item.used_by.length ? <span className="sm trunc">{r.item.used_by.join(", ")}</span> : <span className="badge b-warn">orphan</span>) },
          { id: "managed", header: "Managed", cell: (r) => (r.item.managed ? <span className="badge b-acc">Forge</span> : <span className="faint">—</span>) },
          { id: "created", header: "Created", sort: (r) => -(r.item.created ?? 0), cell: (r) => (r.item.created ? <span className="sm muted" title={time(r.item.created)}>{ago(r.item.created)}</span> : "—") },
          { id: "mount", header: "Mount point", hidden: true, cell: (r) => <span className="mono xs trunc">{r.item.mountpoint ?? "—"}</span> },
        ]}
      />
    </>
  );
}

function NetworksTab({ ids, groups }: { ids: string[]; groups?: GroupLevel<Row<DockerNetwork>>[] }) {
  const { rows, loading, failed } = flatten(useDockerAcross("networks", ids));
  return (
    <>
      <Failed lists={failed} />
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.node}:${r.item.id || r.item.name}`}
        noun="networks"
        storageKey="docker-networks"
        loading={loading}
        text={(r) => `${r.item.name} ${r.item.subnets.join(" ")}`}
        quick={{ get: (r) => r.item.scope ?? "local", tone: () => "" }}
        facets={[{ label: "Driver", get: (r) => r.item.driver }]}
        groupBy={groups}
        empty={<FEmpty icon={<Network className="i" />} title="No networks">No Docker networks on these nodes.</FEmpty>}
        columns={[
          { id: "name", header: "Name", sort: (r) => r.item.name, cell: (r) => <span className="mono nm trunc" title={r.item.name}>{r.item.name}</span> },
          { id: "driver", header: "Driver", sort: (r) => r.item.driver, cell: (r) => r.item.driver || "—" },
          { id: "scope", header: "Scope", cell: (r) => r.item.scope ?? "—" },
          { id: "subnet", header: "Subnet", cell: (r) => (r.item.subnets.length ? <span className="mono">{r.item.subnets.join(", ")}</span> : <span className="faint">—</span>) },
          { id: "containers", header: "Containers", right: true, sort: (r) => r.item.containers, cell: (r) => r.item.containers },
          { id: "flags", header: "", label: "Flags", cell: (r) => <span className="row" style={{ gap: 4 }}>{r.item.protected && <span className="badge b-line" title="Docker's or Forge's own network">built-in</span>}{r.item.internal && <span className="badge b-line">internal</span>}</span> },
        ]}
      />
    </>
  );
}
