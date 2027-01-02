import { Link } from "@tanstack/react-router";
import { Boxes, Loader2, Server } from "lucide-react";
import type { ReactNode } from "react";

import { ISSUE_TEXT, type AgentVersionRow } from "../../api/agentUpdates";
import type { Cluster } from "../../api/types";
import { Button } from "../ui";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Pill, StatusBadge, type FTone } from "../ui/forge";
import { agentState, eligible, issueList, nodeLabel, versionKey } from "./agentRow";

const TONE: Record<ReturnType<typeof agentState>, FTone> = { current: "ok", ahead: "acc", outdated: "warn", "needs reinstall": "bad" };
const UNASSIGNED = "Unassigned";
const platform = (n: AgentVersionRow) => (n.os || n.arch ? `${n.os || "—"}/${n.arch || "—"}` : "—");

function whyDisabled(n: AgentVersionRow): string | null {
  if (n.verdict === "needs_reinstall") return issueList(n.reasons);
  if (n.status !== "online") return "The node is offline";
  return eligible(n) ? null : "The agent cannot update itself now";
}

/** Every node's agent against the version on offer. */
export function AgentsTable({
  rows,
  clusters,
  target,
  sub,
  aside,
  loading,
  error,
  updating,
  onUpdate,
}: {
  rows: AgentVersionRow[];
  /** The cluster of a node, by node id. */
  clusters: ReadonlyMap<string, Cluster>;
  target: string;
  sub: string;
  aside: ReactNode;
  loading: boolean;
  error: unknown;
  /** The node whose update is being started. */
  updating: string | null;
  onUpdate: (id: string) => void;
}) {
  const clusterName = (n: AgentVersionRow) => clusters.get(n.id)?.name ?? UNASSIGNED;

  const columns: Column<AgentVersionRow>[] = [
    {
      id: "node",
      header: "Node",
      sort: (n) => nodeLabel(n).toLowerCase(),
      cell: (n) => (
        <span className="inline-flex flex-wrap items-center gap-x-2 gap-y-1">
          <Link to="/nodes/$nodeId" params={{ nodeId: n.id }} className="nm" title={n.hostname}>
            {nodeLabel(n)}
          </Link>
          {clusters.has(n.id) && (
            <Pill tone="line" className="upd-cl" title={`Cluster ${clusterName(n)}`}>
              <Boxes className="i" />
              {clusterName(n)}
            </Pill>
          )}
        </span>
      ),
    },
    { id: "status", header: "Status", sort: (n) => n.status, cell: (n) => <StatusBadge status={n.status} /> },
    { id: "platform", header: "Platform", sort: platform, cell: (n) => <span className="mono muted">{platform(n)}</span> },
    { id: "version", header: "Agent version", sort: (n) => versionKey(n.agent_version), cell: (n) => <span className="mono">{n.agent_version || "unknown"}</span> },
    {
      id: "state",
      header: "Update",
      sort: agentState,
      cell: (n) => {
        const state = agentState(n);
        const why = state === "needs reinstall" ? issueList(n.reasons) : state === "ahead" ? `Newer than ${target || "the version on offer"}; updates leave it alone` : undefined;

        return (
          <span className="inline-flex flex-wrap items-center gap-1.5">
            <Pill tone={TONE[state]} title={why}>
              {state}
            </Pill>
            {n.outdated && n.warnings.includes("ephemeral_container") && <Pill title={ISSUE_TEXT.ephemeral_container}>container</Pill>}
          </span>
        );
      },
    },
    {
      id: "act",
      header: "",
      label: "Actions",
      right: true,
      width: "110px",
      cell: (n) => {
        if (!n.outdated) return null;
        const why = whyDisabled(n);

        return (
          <Button disabled={why !== null || updating !== null} title={why ?? `Update to ${target || "the version on offer"}`} onClick={() => onUpdate(n.id)}>
            {updating === n.id && <Loader2 className="size-4 animate-spin" />}
            Update
          </Button>
        );
      },
    },
  ];

  return (
    <DataTable<AgentVersionRow>
      title="Agents"
      sub={sub}
      aside={aside}
      rows={rows}
      rowKey={(n) => n.id}
      columns={columns}
      text={(n) => `${nodeLabel(n)} ${n.hostname} ${n.status} ${platform(n)} ${n.agent_version} ${agentState(n)} ${clusters.get(n.id)?.name ?? ""}`}
      placeholder="Search node, cluster or version"
      noun="nodes"
      sort="node"
      storageKey="agent-updates"
      quick={{ get: agentState, tone: (v) => TONE[v as keyof typeof TONE] ?? "" }}
      facets={[
        { label: "Cluster", get: clusterName },
        { label: "Status", get: (n) => n.status },
        { label: "Platform", get: platform },
        { label: "Version", get: (n) => n.agent_version || "unknown" },
      ]}
      loading={loading}
      error={error}
      empty={
        <FEmpty icon={<Server className="i" />} title="No nodes yet">
          Add a node to see its agent version here.
        </FEmpty>
      }
    />
  );
}
