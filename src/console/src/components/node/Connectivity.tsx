// Node › Networks › Connectivity to every other node, nested by node group:
// the peer, the networks this node shares with it, its address, the latest
// probe result and latency. Probes run from this node via its agent (ICMP, or
// a TCP connect to SSH when ping is filtered) to its cluster peers and the
// control node; other nodes are listed as "not probed".
import { Play, Waypoints } from "lucide-react";
import { useEffect, useState } from "react";

import { useConnectivity, useRunProbe, useServers, type ProbeResult, type ProbeRun } from "../../api/hooks";
import { nodeInterfaces } from "../../api/infra";
import { nodeName, type Server } from "../../api/types";
import { errorText, useToast } from "../../app/toast";
import { Sparkline } from "../charts/TimeSeries";
import { GroupChip, useNodeGroups } from "../cluster/groups";
import { Latency, NetChip, NodeLink } from "../infra/parts";
import { leaseOf, useClusterFabric } from "../IpTag";
import { Select, ago, time } from "../ui";
import { DataTable } from "../ui/datatable";
import { FEmpty, StatusBadge } from "../ui/forge";

const AUTO = [
  { label: "Manual", ms: 0 },
  { label: "Every 30 s", ms: 30_000 },
  { label: "Every 1 min", ms: 60_000 },
  { label: "Every 5 min", ms: 300_000 },
];

interface Link {
  peer: Server;
  /** Networks both nodes have an address on (CIDRs, plus forge-mesh). */
  via: string[];
  address?: string;
  /** In the probe list (cluster peers and the control node). */
  probed: boolean;
  result?: ProbeResult;
  trend: (number | null)[];
}

const statusOf = (l: Link) => (!l.probed ? "not probed" : !l.result ? "not checked" : l.result.reachable ? "up" : "unreachable");

/** Probe results of a run, always an array. */
const resultsOf = (r: ProbeRun | undefined): ProbeResult[] => (Array.isArray(r?.results) ? r.results : []);

/** Connectivity from `node` to every other node. */
export function Connectivity({ node }: { node: Server }) {
  const toast = useToast();
  const data = useConnectivity(node.id);
  const servers = useServers();
  const fabric = useClusterFabric(node.cluster_id).data;
  const run = useRunProbe(node.id);
  const [count, setCount] = useState(4);
  const [auto, setAuto] = useState(0);
  const online = node.status === "online";
  const peers = Array.isArray(data.data?.peers) ? data.data.peers : [];
  const runs = Array.isArray(data.data?.runs) ? data.data.runs : [];
  const lastRun = runs[runs.length - 1];
  const others = (Array.isArray(servers.data) ? servers.data : []).filter((s) => s.id !== node.id && s.status !== "revoked");
  const groups = useNodeGroups(others);

  const go = () =>
    run.mutate(count, {
      onSuccess: (r) => {
        if (r.status !== "succeeded") toast(r.error ?? "The check did not finish in time; results appear when it does.", "error");
      },
      onError: (e) => toast(errorText(e), "error"),
    });

  useEffect(() => {
    if (!auto || !online || peers.length === 0) return;
    const id = setInterval(() => {
      if (!run.isPending) go();
    }, auto);
    return () => clearInterval(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the timer restarts only when the schedule changes; `go` and `run` are fresh each render
  }, [auto, online, peers.length]);

  const mine = nodeInterfaces(node);
  const myMesh = leaseOf(fabric, "node", node.id);
  const links: Link[] = others.map((peer) => {
    const theirs = nodeInterfaces(peer);
    const shared = mine.filter((i) => i.cidr && theirs.some((t) => t.cidr === i.cidr)).map((i) => i.cidr!);
    const peerMesh = peer.cluster_id && peer.cluster_id === node.cluster_id ? leaseOf(fabric, "node", peer.id) : undefined;
    const via = [...new Set(shared), ...(myMesh && peerMesh ? ["forge-mesh"] : [])];
    const probe = peers.find((p) => p.server_id === peer.id);
    const address = theirs.find((t) => t.cidr && shared.includes(t.cidr))?.address || theirs[0]?.address || peerMesh || probe?.target;
    return {
      peer,
      via,
      address,
      probed: !!probe,
      result: resultsOf(lastRun).find((r) => r.server_id === peer.id),
      trend: runs.slice(-30).map((r) => resultsOf(r).find((x) => x.server_id === peer.id)?.latency_ms ?? null),
    };
  });
  const groupOf = (l: Link) => groups.find((g) => g.nodes.some((n) => n.id === l.peer.id));

  return (
    <div className="col" style={{ gap: 8 }}>
      <div className="row wrap" style={{ gap: 10 }}>
        <h3 className="sm" style={{ margin: 0 }}>
          Connectivity to other nodes
        </h3>
        <span className="xs faint" title={lastRun ? time(lastRun.t) : undefined}>
          {lastRun ? `last check ${ago(lastRun.t)}` : "not checked yet"} · from this node, over its own path
        </span>
        <div className="row wrap xs muted" style={{ marginLeft: "auto", gap: 8 }}>
          <label className="row" style={{ gap: 6 }}>
            Packets
            <Select className="w-auto py-1 text-xs" value={count} onChange={(e) => setCount(Number(e.target.value))}>
              {[1, 3, 4, 5, 10].map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </Select>
          </label>
          <label className="row" style={{ gap: 6 }}>
            Repeat
            <Select className="w-auto py-1 text-xs" value={auto} onChange={(e) => setAuto(Number(e.target.value))}>
              {AUTO.map((a) => (
                <option key={a.ms} value={a.ms}>
                  {a.label}
                </option>
              ))}
            </Select>
          </label>
          <button type="button" className="btn sm pri" disabled={!online || peers.length === 0 || run.isPending} onClick={go} title={online ? (peers.length ? "Probe every peer now" : "No peers to probe") : "The agent must be online"}>
            <Play className={`i ${run.isPending ? "animate-pulse" : ""}`} />
            {run.isPending ? "Checking…" : "Run checks"}
          </button>
        </div>
      </div>
      <DataTable
        rows={links}
        rowKey={(l) => l.peer.id}
        noun="links"
        loading={servers.isLoading || data.isLoading}
        error={data.error ?? servers.error}
        text={(l) => `${nodeName(l.peer)} ${l.address ?? ""} ${l.via.join(" ")}`}
        quick={{ get: statusOf, tone: (v) => (v === "up" ? "ok" : v === "unreachable" ? "bad" : "") }}
        facets={[{ label: "Network", get: (l) => l.via[0] ?? "— none shared" }]}
        groupBy={[
          {
            label: "Group",
            get: (l) => groupOf(l)?.key ?? "ungrouped",
            render: (_k, m) => {
              const g = m[0] ? groupOf(m[0]) : undefined;
              return g ? <GroupChip group={g} /> : <span>Nodes</span>;
            },
            aside: (_k, m) => {
              const down = m.filter((l) => statusOf(l) === "unreachable").length;
              const up = m.filter((l) => statusOf(l) === "up").length;
              return down ? <StatusBadge status="failed" label={`${down} down`} /> : up ? <StatusBadge status="ok" label="reachable" /> : <StatusBadge status="unknown" label="not checked" tone="" />;
            },
          },
        ]}
        sort="peer"
        columns={[
          { id: "peer", header: "Peer", sort: (l) => nodeName(l.peer), cell: (l) => <span className="row" style={{ gap: 6 }}><NodeLink node={l.peer} />{l.peer.role === "control" && <span className="badge b-acc">control</span>}</span> },
          {
            id: "via",
            header: "Via",
            cell: (l) =>
              l.via.length ? (
                <span className="row wrap" style={{ gap: 4 }}>
                  {l.via.map((v) => (
                    <NetChip key={v} label={v} />
                  ))}
                </span>
              ) : (
                <span className="faint" title="The two nodes report no address on the same network">—</span>
              ),
          },
          { id: "addr", header: "Peer address", cell: (l) => (l.address ? <span className="mono sm">{l.address}</span> : <span className="faint">—</span>) },
          {
            id: "status",
            header: "Status",
            sort: statusOf,
            cell: (l) => {
              const s = statusOf(l);
              const why = !l.probed ? "Probes go to this node's cluster peers and the control node" : l.result?.error;
              return (
                <span title={why}>
                  <StatusBadge status={s} tone={s === "up" ? "ok" : s === "unreachable" ? "bad" : ""} />
                </span>
              );
            },
          },
          { id: "latency", header: "Latency", right: true, sort: (l) => l.result?.latency_ms ?? 1e9, cell: (l) => <Latency ms={l.result?.reachable ? l.result.latency_ms : undefined} /> },
          { id: "loss", header: "Loss", right: true, hidden: true, cell: (l) => (l.result?.loss_percent !== undefined ? <span className={`mono ${l.result.loss_percent > 0 ? "t-warn" : ""}`}>{l.result.loss_percent}%</span> : <span className="faint">—</span>) },
          { id: "method", header: "Method", hidden: true, cell: (l) => <span className="xs muted">{l.result?.method === "tcp" ? "TCP connect" : l.result?.method === "icmp" ? "ICMP" : "—"}</span> },
          { id: "trend", header: "Trend", cell: (l) => <Sparkline values={l.trend} /> },
        ]}
        empty={
          <FEmpty icon={<Waypoints className="i" />} title="No other nodes">
            Add a node to check connectivity to it.
          </FEmpty>
        }
      />
    </div>
  );
}
