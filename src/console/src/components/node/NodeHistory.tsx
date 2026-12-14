import { History } from "lucide-react";
import { useState } from "react";

import { analyticsUnavailable, useNodeReport, type Peak, type ProcessUsage } from "../../api/analytics";
import type { Server } from "../../api/types";
import { TimeSeries, fmtPct } from "../charts/TimeSeries";
import { bytes, bytesRate } from "../../lib/format";
import { Empty, ErrorNote, Select, Table, Td } from "../ui";
import { Card } from "../ui/forge";

const WINDOWS = [
  { label: "1 hour", hours: 1 },
  { label: "24 hours", hours: 24 },
  { label: "7 days", hours: 168 },
  { label: "30 days", hours: 720 },
];

const pct = (a: number, b: number) => (b > 0 ? (a / b) * 100 : 0);
const when = (t: number) => new Date(t).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

function PeakTile({ label, peak }: { label: string; peak: Peak | null }) {
  const tone = !peak ? "faint" : peak.value > 90 ? "t-bad" : peak.value > 75 ? "t-warn" : "";
  return (
    <div className="card kpi">
      <div className="k-txt grow">
        <div className="l">{label}</div>
        <div className={`v ${tone}`}>{peak ? fmtPct(peak.value) : "—"}</div>
        <div className="s">{peak ? when(peak.t) : "no data in this window"}</div>
      </div>
    </div>
  );
}

function Processes({ rows, by }: { rows: ProcessUsage[]; by: "cpu" | "mem" }) {
  if (rows.length === 0) return <p className="px-4 py-6 text-sm-dense text-muted">No process data in this window yet.</p>;
  return (
    <Table head={["Process", "User", by === "cpu" ? "Avg CPU" : "Avg memory", by === "cpu" ? "Max CPU" : "Max memory", "Minutes in top"]}>
      {rows.map((p) => (
        <tr key={`${p.name}\u0000${p.user}`} className="hover:bg-panel-2/60">
          <Td className="max-w-[320px]">
            <div className="truncate font-mono text-xs font-medium">{p.name}</div>
            <div className="truncate font-mono text-2xs text-faint" title={p.cmd}>
              {p.cmd}
            </div>
          </Td>
          <Td className="text-xs text-muted">{p.user || "—"}</Td>
          <Td className="tabular-nums">{by === "cpu" ? fmtPct(p.cpu_avg) : bytes(p.mem_avg)}</Td>
          <Td className="tabular-nums">{by === "cpu" ? fmtPct(p.cpu_max) : bytes(p.mem_max)}</Td>
          <Td className="tabular-nums text-muted">{p.minutes}</Td>
        </tr>
      ))}
    </Table>
  );
}

/** History in the overview's left column: peaks, trends and top processes from the analytics database. */
export function NodeHistory({ node }: { node: Server }) {
  const [hours, setHours] = useState(24);
  const q = useNodeReport(node.id, hours);
  const r = q.data;
  const off = analyticsUnavailable(q.error);
  const accent = "var(--color-accent)";
  const accent2 = "var(--color-accent-2)";
  const warn = "var(--color-warn)";
  const to = r?.to ?? Date.now();
  const from = r?.from ?? to - hours * 3_600_000;
  const pts = r?.points ?? [];
  const times = pts.map((p) => p.t);

  return (
    <>
      <div className="row wrap xs muted" style={{ gap: 10 }}>
        <span className="row" style={{ gap: 6 }}>
          <History className="i" />
          {r ? `${r.resolution === "minute" ? "One point per minute" : "One point per hour"} · ${pts.length} points` : "History"}
        </span>
        <label className="row" style={{ marginLeft: "auto", gap: 6 }}>
          Window
          <Select className="w-auto py-1 text-xs" value={hours} onChange={(e) => setHours(Number(e.target.value))}>
            {WINDOWS.map((w) => (
              <option key={w.hours} value={w.hours}>
                {w.label}
              </option>
            ))}
          </Select>
        </label>
      </div>

      {off ? (
        <Card>
          <Empty icon={<History className="size-5" />} title="History is not available">
            {off}
          </Empty>
        </Card>
      ) : (
        <ErrorNote error={q.error} />
      )}

      {r && (
        <>
          <div className="grid g3">
            <PeakTile label="Peak CPU" peak={r.cpu_peak} />
            <PeakTile label="Peak memory" peak={r.mem_peak} />
            <PeakTile label="Peak disk" peak={r.disk_peak} />
          </div>
          <Card title="CPU" aside={<span className="xs faint">average and highest per point</span>}>
            <TimeSeries
              times={times}
              from={from}
              to={to}
              max={100}
              format={fmtPct}
              series={[
                { label: "Average", color: accent, values: pts.map((p) => p.cpu_avg) },
                { label: "Highest", color: warn, values: pts.map((p) => p.cpu_max) },
              ]}
            />
          </Card>
          <Card title="Memory" aside={<span className="xs faint">used, average per point</span>}>
            <TimeSeries times={times} from={from} to={to} max={Math.max(0, ...pts.map((p) => p.mem_total)) || undefined} format={bytes} series={[{ label: "Used", color: accent2, values: pts.map((p) => p.mem_used) }]} />
          </Card>
          <Card title="Network" aside={<span className="xs faint">average throughput</span>}>
            <TimeSeries
              times={times}
              from={from}
              to={to}
              format={bytesRate}
              series={[
                { label: "In", color: accent, values: pts.map((p) => p.rx) },
                { label: "Out", color: accent2, values: pts.map((p) => p.tx) },
              ]}
            />
          </Card>
          <Card title="Disk" aside={<span className="xs faint">used, percent of local disks</span>}>
            <TimeSeries times={times} from={from} to={to} max={100} format={fmtPct} series={[{ label: "Disk", color: accent, values: pts.map((p) => (p.disk_total ? pct(p.disk_used, p.disk_total) : null)) }]} />
          </Card>
          <Card title="Top processes by CPU" sub="The ten that used the most CPU in this window" flush>
            <Processes rows={r.top_cpu} by="cpu" />
          </Card>
          <Card title="Top processes by memory" sub="The ten that used the most memory in this window" flush>
            <Processes rows={r.top_mem} by="mem" />
          </Card>
        </>
      )}
    </>
  );
}
