// The containers table of the redesign (design/plans/mockups/docker.html):
// search, state pills, a Managed facet, optional nesting by node, and per-row
// logs, shell, restart and adopt. Used by the Docker page and a cluster's
// Containers tab.
import { Link } from "@tanstack/react-router";
import { Box, Loader2, RotateCw, ScrollText, SquareTerminal, UserPlus } from "lucide-react";
import { useState, type ReactNode } from "react";

import { nodeBrowseHost, type ContainerSummary } from "../../api/hooks";
import { useFleetContainerAction } from "../../api/infra";
import { nodeName, type Server as Node } from "../../api/types";
import { useTerminals } from "../../app/terminals";
import { errorText, useToast } from "../../app/toast";
import { AdoptContainerDialog, isForgeServiceContainer } from "../AdoptContainer";
import { Confirm, ago, time } from "../ui";
import { DataTable, type GroupLevel } from "../ui/datatable";
import { FEmpty, StatusBadge } from "../ui/forge";
import { ContainerImage } from "./ContainerImage";
import { ContainerPorts } from "./ContainerPorts";
import { OwnerLink } from "./OwnerLink";
import { useOwnerResolver } from "./owner";
import { shortId } from "../../lib/shortId";

/** One item of a node's Docker list, with the node it is on. */
export interface NodeRow<T> {
  node: string;
  item: T;
}
type Row<T> = NodeRow<T>;

/** Docker's state word with the redesign tone (exited reads as stopped). */
const stateTone = (s: string) => (s === "running" ? "ok" : s === "restarting" || s === "paused" || s === "created" ? "warn" : s === "exited" || s === "dead" ? "bad" : "");

interface ContainersTableProps {
  rows: Row<ContainerSummary>[];
  groups?: GroupLevel<Row<ContainerSummary>>[];
  nodeOf: (id: string) => Node | undefined;
  loading: boolean;
  error: unknown;
  /** View settings key; the Docker page's by default. */
  storageKey?: string;
  /** Shown when there are no containers at all. */
  empty?: ReactNode;
  /** Buttons at the right end of the filter bar. */
  actions?: ReactNode;
  /** Adds a Node facet and searches node names (tables across nodes). */
  byNode?: boolean;
}

/** Containers across one or more nodes. */
export function ContainersTable({ rows, groups, nodeOf, loading, error, storageKey = "docker-containers", empty, actions, byNode }: ContainersTableProps) {
  const owner = useOwnerResolver();
  const [adopting, setAdopting] = useState<Row<ContainerSummary>>();
  const nameOf = (id: string) => {
    const n = nodeOf(id);
    return n ? nodeName(n) : shortId(id);
  };
  const hostOf = (id: string) => {
    const n = nodeOf(id);
    return n && nodeBrowseHost(n);
  };
  return (
    <>
      <DataTable
        rows={rows}
        rowKey={(r) => `${r.node}:${r.item.id}`}
        noun="containers"
        storageKey={storageKey}
        loading={loading}
        error={error}
        placeholder="Search name or image…"
        text={(r) => `${r.item.name} ${r.item.image}${byNode ? ` ${nameOf(r.node)}` : ""}`}
        quick={{ get: (r) => r.item.state, tone: stateTone }}
        facets={[{ label: "Managed", get: (r) => (owner(r.node, r.item.name, r.item.labels) ? "Forge" : "Unmanaged") }, ...(byNode ? [{ label: "Node", get: (r: Row<ContainerSummary>) => nameOf(r.node) }] : [])]}
        actions={actions}
        groupBy={groups}
        empty={empty ?? <FEmpty icon={<Box className="i" />} title="No containers">Nothing runs in Docker on these nodes.</FEmpty>}
        columns={[
          {
            id: "name",
            header: "Name",
            sort: (r) => r.item.name,
            cell: (r) => (
              <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: r.node, containerId: r.item.id }} className="mono nm trunc" title={r.item.name} style={{ display: "block", maxWidth: 260 }}>
                {r.item.name}
              </Link>
            ),
          },
          { id: "state", header: "State", sort: (r) => r.item.state, cell: (r) => <StatusBadge status={r.item.state} tone={stateTone(r.item.state)} label={r.item.state} /> },
          { id: "image", header: "Image", sort: (r) => r.item.image, cell: (r) => <ContainerImage server={r.node} container={r.item.name} image={r.item.image} /> },
          { id: "ports", header: "Ports", cell: (r) => <ContainerPorts ports={r.item.ports} address={hostOf(r.node)} /> },
          { id: "status", header: "Status", hidden: true, cell: (r) => <span className="sm muted">{r.item.status || "—"}</span> },
          { id: "created", header: "Created", hidden: true, sort: (r) => -r.item.created, cell: (r) => (r.item.created ? <span className="sm muted" title={time(r.item.created * (r.item.created < 1e12 ? 1000 : 1))}>{ago(r.item.created * (r.item.created < 1e12 ? 1000 : 1))}</span> : "—") },
          {
            id: "service",
            header: "Service",
            cell: (r) => {
              const o = owner(r.node, r.item.name, r.item.labels);
              if (o) return <OwnerLink owner={o} compact />;
              if (isForgeServiceContainer(r.item.name)) return <span className="faint">—</span>;
              return (
                <button type="button" className="btn sm" onClick={() => setAdopting(r)} title="Take over this container as a Forge service, without a restart">
                  <UserPlus className="i" />
                  Adopt
                </button>
              );
            },
          },
          { id: "actions", header: "", label: "Actions", right: true, width: "110px", cell: (r) => <ContainerActions row={r} node={nodeOf(r.node)} /> },
        ]}
      />
      {adopting && <AdoptContainerDialog serverId={adopting.node} container={adopting.item.name} onClose={() => setAdopting(undefined)} />}
    </>
  );
}

function ContainerActions({ row, node }: { row: Row<ContainerSummary>; node?: Node }) {
  const action = useFleetContainerAction(row.node);
  const terminals = useTerminals();
  const toast = useToast();
  const [confirm, setConfirm] = useState(false);
  const running = row.item.state === "running";
  return (
    <div className="row" style={{ gap: 2, justifyContent: "flex-end" }}>
      <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: row.node, containerId: row.item.id }} search={{ tab: "logs" }} className="btn sm ghost" aria-label={`Logs of ${row.item.name}`} title="Logs">
        <ScrollText className="i" />
      </Link>
      <button
        type="button"
        className="btn sm ghost"
        aria-label={`Shell in ${row.item.name}`}
        title={running && node ? "Shell in the container" : "The container is not running"}
        disabled={!running || !node}
        onClick={() => node && terminals.openContainer(node, { id: row.item.id, name: row.item.name })}
      >
        <SquareTerminal className="i" />
      </button>
      <button type="button" className="btn sm ghost" aria-label={`Restart ${row.item.name}`} title="Restart" disabled={action.isPending} onClick={() => setConfirm(true)}>
        {action.isPending ? <Loader2 className="i animate-spin" /> : <RotateCw className="i" />}
      </button>
      {confirm && (
        <Confirm
          open
          onOpenChange={setConfirm}
          title={`Restart ${row.item.name}?`}
          body={`Runs docker restart on ${node ? nodeName(node) : "its node"}. Anything it serves is unavailable for a few seconds.`}
          confirmLabel="Restart"
          busy={action.isPending}
          onConfirm={() =>
            action.mutate(
              { op: "restart", id: row.item.id },
              {
                onSuccess: (r) => {
                  setConfirm(false);
                  if (r.status === "failed") toast(r.error ?? "Restart failed", "error");
                  else toast(`Restarting ${row.item.name}`);
                },
                onError: (e) => toast(errorText(e), "error"),
              },
            )
          }
        />
      )}
    </div>
  );
}
