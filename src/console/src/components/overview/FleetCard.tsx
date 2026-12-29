// The fleet's CPU and memory over time, and what each node uses now.
import { Link } from "@tanstack/react-router";
import { Activity } from "lucide-react";
import { useState } from "react";

import { useLatestMetrics } from "../../api/hooks";
import { useMetricsHistory } from "../../api/metrics";
import { type Server, type Service, nodeName } from "../../api/types";
import { useTraffic } from "../../api/traffic";
import { bytesRate } from "../../lib/format";
import { TimeSeries, fmtPct } from "../charts/TimeSeries";
import { Usage, nodeState, usageOf } from "../infra/parts";
import { Card, StatusBadge } from "../ui/forge";
import { Segmented } from "../ui/views";

const HOUR = 3_600_000;
const RANGES = [
  { id: "24h", label: "24 h", spanMs: 24 * HOUR, bucketMs: HOUR / 2 },
  { id: "7d", label: "7 days", spanMs: 168 * HOUR, bucketMs: 4 * HOUR },
] as const;
type Range = (typeof RANGES)[number]["id"];
const NODES = 6;

export function FleetCard({ nodes, services }: { nodes: Server[]; services: Service[] }) {
  const [range, setRange] = useState<Range>("24h");
  const r = RANGES.find((x) => x.id === range) ?? RANGES[0];
  const h = useMetricsHistory({ spanMs: r.spanMs, bucketMs: r.bucketMs });
  const latest = useLatestMetrics().data;
  const traffic = useTraffic().data;
  const points = h.data?.points ?? [];
  const last = [...points].reverse().find((p) => p.cpu_pct !== null || p.mem_pct !== null);
  const usedBy = (n: Server) => usageOf(n.status === "online" && latest && typeof latest === "object" ? latest[n.id] : undefined);
  const load = (n: Server) => Math.max(usedBy(n).cpu ?? 0, usedBy(n).mem ?? 0, usedBy(n).disk ?? 0);
  // Offline nodes first, then the fullest.
  const rows = [...nodes].sort((a, b) => Number(b.status === "offline") - Number(a.status === "offline") || load(b) - load(a)).slice(0, NODES);
  const placed = (id: string) => services.filter((s) => (s.instances ?? []).some((i) => i.server_id === id)).length;
  const to = points.at(-1)?.t ?? 0;

  return (
    <Card
      title="Fleet"
      icon={<Activity className="i" />}
      aside={
        <>
          <Segmented<Range> label="Time range" value={range} options={RANGES} onChange={setRange} />
          <Link className="btn sm" to="/nodes">All nodes</Link>
        </>
      }
    >
      <div className="ov-fleet-lg">
        <span><i style={{ background: "var(--color-accent)" }} />CPU <b>{last?.cpu_pct == null ? "—" : fmtPct(last.cpu_pct)}</b></span>
        <span><i style={{ background: "var(--color-orange)" }} />Memory <b>{last?.mem_pct == null ? "—" : fmtPct(last.mem_pct)}</b></span>
        {traffic && traffic.total.requests > 0 && (
          <span className="muted">
            {Math.round((traffic.total.requests / traffic.window_secs) * 10) / 10} requests/s · {bytesRate(traffic.total.out_bps)} out
          </span>
        )}
      </div>
      {points.length > 1 ? (
        <TimeSeries
          times={points.map((p) => p.t)}
          from={points[0]?.t ?? 0}
          to={to}
          max={100}
          height={150}
          format={fmtPct}
          series={[
            { label: "CPU", color: "var(--color-accent)", values: points.map((p) => p.cpu_pct) },
            { label: "Memory", color: "var(--color-orange)", values: points.map((p) => p.mem_pct) },
          ]}
        />
      ) : (
        <p className="sm muted">{h.isError ? "The history could not be loaded." : h.isLoading ? "Loading the history…" : "No history yet. It appears once nodes have reported for a while."}</p>
      )}
      {rows.length > 0 && (
        <div className="ov-nodes" role="table" aria-label="Nodes">
          <div className="h" role="row">
            {["Node", "CPU", "Memory", "Disk", "Services"].map((t) => (
              <span key={t} role="columnheader">{t}</span>
            ))}
          </div>
          {rows.map((n) => {
            const u = usedBy(n);
            return (
              <Link key={n.id} role="row" to="/nodes/$nodeId" params={{ nodeId: n.id }}>
                <span role="cell" className="row">
                  <b className="trunc" title={nodeName(n)}>{nodeName(n)}</b>
                  {nodeState(n) !== "online" && <StatusBadge status={nodeState(n)} />}
                </span>
                <span role="cell" data-l="CPU"><Usage value={u.cpu} /></span>
                <span role="cell" data-l="Memory"><Usage value={u.mem} /></span>
                <span role="cell" data-l="Disk"><Usage value={u.disk} /></span>
                <span role="cell" data-l="Services" className="mono sm">{placed(n.id) || "—"}</span>
              </Link>
            );
          })}
        </div>
      )}
    </Card>
  );
}
