// Node › Overview (design/plans/mockups/node.html#overview): CPU, memory and
// disk KPIs with a 24 h sparkline, then two columns (charts on the left,
// System and Replicas here on the right), then storage and container charts.
import { Activity, Cpu, HardDrive, MemoryStick } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";

import { useNodeReport, type NodePoint } from "../../api/analytics";
import { useNodeMetrics, type MetricSample, type Volume } from "../../api/hooks";
import type { Server } from "../../api/types";
import { bytes, bytesRate, uptime } from "../../lib/format";
import { MiniArea, type MiniPoint } from "../charts/Mini";
import { TimeSeries, fmtPct } from "../charts/TimeSeries";
import { ContainerCharts } from "../containers/ContainerCharts";
import { ErrorNote, Meter, Select } from "../ui";
import { Card, Kpi } from "../ui/forge";
import { NodeHistory } from "./NodeHistory";
import { ReplicasCard, SystemCard } from "./NodeSystem";

const RANGES = [
  { label: "5 min", ms: 5 * 60_000 },
  { label: "15 min", ms: 15 * 60_000 },
  { label: "1 hour", ms: 60 * 60_000 },
];
const REFRESH = [
  { label: "3 s", ms: 3000 },
  { label: "5 s", ms: 5000 },
  { label: "10 s", ms: 10_000 },
  { label: "30 s", ms: 30_000 },
  { label: "Paused", ms: 0 },
];
const KEEP = 60 * 60_000;

const pct = (a: number, b: number) => (b > 0 ? (a / b) * 100 : 0);
const hhmm = (t: number) => new Date(t).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

/** At most `n` points: averages of equal slices, so a 24 h minute series fits a sparkline. */
function squeeze<T extends { t: number }>(rows: T[], n: number, val: (r: T) => number | null): MiniPoint[] {
  if (!rows.length) return [];
  const size = Math.max(1, Math.ceil(rows.length / n));
  const out: MiniPoint[] = [];
  for (let i = 0; i < rows.length; i += size) {
    const part = rows.slice(i, i + size);
    const vs = part.map(val).filter((v): v is number => v !== null && Number.isFinite(v));
    out.push({ v: vs.length ? Math.round((vs.reduce((a, b) => a + b, 0) / vs.length) * 10) / 10 : null, label: hhmm(part[0]!.t) });
  }
  return out;
}

/** The three KPI tiles. Sparklines show the last 24 h from analytics, or the live window when analytics is off. */
function KpiRow({ latest, samples, points }: { latest?: MetricSample; samples: MetricSample[]; points: NodePoint[] }) {
  const hist = points.length > 1;
  const win = hist ? "24h" : "live";
  const series = (fromHist: (p: NodePoint) => number | null, fromLive: (s: MetricSample) => number | null) => (hist ? squeeze(points, 48, fromHist) : squeeze(samples, 48, fromLive));
  const cpu = series((p) => p.cpu_avg, (s) => s.cpu);
  const mem = series((p) => (p.mem_total ? pct(p.mem_used, p.mem_total) : null), (s) => (s.mem_total ? pct(s.mem_used, s.mem_total) : null));
  const disk = series((p) => (p.disk_total ? pct(p.disk_used, p.disk_total) : null), (s) => (s.disk_total ? pct(s.disk_used, s.disk_total) : null));
  const art = (pts: MiniPoint[], cap: string, color: "acc" | "acc2" | "vio") => (pts.length > 1 ? <MiniArea points={pts} unit="%" color={color} caption={`${cap} · ${win}`} max={100} /> : undefined);
  const memPct = latest?.mem_total ? pct(latest.mem_used, latest.mem_total) : undefined;
  const diskPct = latest?.disk_total ? pct(latest.disk_used, latest.disk_total) : undefined;
  const tone = (v?: number) => (v === undefined ? undefined : v > 90 ? ("bad" as const) : v > 80 ? ("warn" as const) : undefined);
  return (
    <div className="grid g3">
      <Kpi label="CPU" icon={<Cpu className="i" />} value={latest ? fmtPct(latest.cpu) : "—"} sub={latest ? `${latest.cpus} cores · load ${latest.load1.toFixed(2)}` : "no sample yet"} art={art(cpu, "CPU", "acc")} tone={tone(latest?.cpu)} />
      <Kpi label="Memory" icon={<MemoryStick className="i" />} value={memPct !== undefined ? fmtPct(memPct) : "—"} sub={latest ? `${bytes(latest.mem_used)} of ${bytes(latest.mem_total)}` : "no sample yet"} art={art(mem, "Memory", "acc2")} tone={tone(memPct)} />
      <Kpi label="Disk" icon={<HardDrive className="i" />} value={diskPct !== undefined ? fmtPct(diskPct) : "—"} sub={latest?.disk_total ? `of ${bytes(latest.disk_total)}` : "no sample yet"} art={art(disk, "Disk", "vio")} tone={tone(diskPct)} />
    </div>
  );
}

/** A chart card with an inline legend in the header. */
function ChartCard({ title, legend, children }: { title: string; legend?: { label: string; color: string; value?: string }[]; children: ReactNode }) {
  return (
    <Card
      title={title}
      aside={legend?.map((l) => (
        <span key={l.label} className="row xs muted" style={{ gap: 5 }}>
          <span className="size-2 rounded-full" style={{ background: l.color }} />
          {l.label}
          {l.value && <b className="mono" style={{ color: "var(--color-fg)" }}>{l.value}</b>}
        </span>
      ))}
    >
      {children}
    </Card>
  );
}

/** Overview tab. The right column (System, Replicas here) stays put and is no taller than the left one, which switches between live and history. */
export function NodeOverview({ node, canEdit }: { node: Server; canEdit: boolean }) {
  const [mode, setMode] = useState<"live" | "history">("live");
  const [range, setRange] = useState(RANGES[1]?.ms ?? 900_000);
  const [refresh, setRefresh] = useState(3000);
  const online = node.status === "online";
  const { samples, volumes, error } = useNodeMetrics(node.id, online ? refresh : 0, KEEP);
  const day = useNodeReport(node.id, 24);
  const latest: MetricSample | undefined = samples[samples.length - 1];

  return (
    <div className="col">
      <div className="split even">
        <div className="col">
          <KpiRow latest={latest} samples={samples} points={day.data?.points ?? []} />
          <div className="row wrap" style={{ gap: 10 }}>
            <div className="seg" role="tablist" aria-label="Live or history">
              {(["live", "history"] as const).map((m) => (
                <button key={m} type="button" role="tab" aria-selected={mode === m} className={mode === m ? "on" : ""} onClick={() => setMode(m)}>
                  {m === "live" ? "Live" : "History"}
                </button>
              ))}
            </div>
            {mode === "live" && (
              <>
                <span className={`row xs ${online && refresh ? "t-ok" : "faint"}`} style={{ gap: 6 }}>
                  <span className={`size-2 rounded-full ${online && refresh ? "animate-pulse bg-ok" : "bg-faint"}`} />
                  {online ? (refresh ? "Live" : "Paused") : "Agent offline: the last samples received"}
                  {latest && <span className="faint">· up {uptime(latest.uptime)}</span>}
                </span>
                <div className="row xs muted" style={{ marginLeft: "auto", gap: 8 }}>
                  <label className="row" style={{ gap: 6 }}>
                    Range
                    <Select className="w-auto py-1 text-xs" value={range} onChange={(e) => setRange(Number(e.target.value))}>
                      {RANGES.map((r) => (
                        <option key={r.ms} value={r.ms}>
                          {r.label}
                        </option>
                      ))}
                    </Select>
                  </label>
                  <label className="row" style={{ gap: 6 }}>
                    Refresh
                    <Select className="w-auto py-1 text-xs" value={refresh} onChange={(e) => setRefresh(Number(e.target.value))} disabled={!online}>
                      {REFRESH.map((r) => (
                        <option key={r.ms} value={r.ms}>
                          {r.label}
                        </option>
                      ))}
                    </Select>
                  </label>
                </div>
              </>
            )}
          </div>
          <ErrorNote error={error} />
          {mode === "live" ? <LiveCharts samples={samples} range={range} part="main" /> : <NodeHistory node={node} />}
        </div>
        <div className="col">
          <SystemCard node={node} canEdit={canEdit} />
          <ReplicasCard node={node} />
        </div>
      </div>

      {mode === "live" && (
        <div className="grid g2">
          <LiveCharts samples={samples} range={range} part="more" />
        </div>
      )}

      <Card title="Storage" aside={<span className="xs faint">{volumes.length ? `${volumes.length} mounted volume${volumes.length === 1 ? "" : "s"}, reported with each sample` : undefined}</span>} flush>
        <Volumes volumes={volumes} online={online} />
      </Card>

      <ContainerCharts server={node.id} />
    </div>
  );
}

/** The live charts over the chosen window: CPU and memory (`main`, left column) or network and disk (`more`, below). */
function LiveCharts({ samples, range, part }: { samples: MetricSample[]; range: number; part: "main" | "more" }) {
  const now = samples.length ? Math.max(Date.now(), samples[samples.length - 1]?.t ?? 0) : Date.now();
  const from = now - range;
  const shown = useMemo(() => samples.filter((s) => s.t >= from), [samples, from]);
  const latest = samples[samples.length - 1];
  const times = shown.map((s) => s.t);
  const accent = "var(--color-accent)";
  const accent2 = "var(--color-accent-2)";
  const warn = "var(--color-warn)";

  if (part === "more") {
    return (
      <>
      <ChartCard
        title="Network"
        legend={[
          { label: "↓ in", color: accent, value: latest ? bytesRate(latest.rx) : undefined },
          { label: "↑ out", color: accent2, value: latest ? bytesRate(latest.tx) : undefined },
        ]}
      >
        <TimeSeries
          times={times}
          from={from}
          to={now}
          format={bytesRate}
          series={[
            { label: "In", color: accent, values: shown.map((s) => s.rx) },
            { label: "Out", color: accent2, values: shown.map((s) => s.tx) },
          ]}
        />
      </ChartCard>
      <ChartCard title="Disk & load" legend={[{ label: "disk used", color: accent, value: latest?.disk_total ? fmtPct(pct(latest.disk_used, latest.disk_total)) : undefined }, { label: "load per core", color: warn }]}>
        <TimeSeries
          times={times}
          from={from}
          to={now}
          max={100}
          format={(v) => v.toFixed(0)}
          series={[
            { label: "Disk %", color: accent, values: shown.map((s) => (s.disk_total ? pct(s.disk_used, s.disk_total) : null)) },
            { label: "Load/core %", color: warn, values: shown.map((s) => (s.cpus ? (s.load1 / s.cpus) * 100 : null)) },
          ]}
        />
      </ChartCard>
      </>
    );
  }

  return (
    <>
      <ChartCard title="CPU" legend={[{ label: "busy", color: accent, value: latest ? fmtPct(latest.cpu) : undefined }]}>
        <TimeSeries times={times} from={from} to={now} max={100} format={fmtPct} series={[{ label: "CPU", color: accent, values: shown.map((s) => s.cpu) }]} />
      </ChartCard>
      <ChartCard
        title="Memory"
        legend={[
          { label: "used", color: accent2, value: latest ? bytes(latest.mem_used) : undefined },
          { label: "swap", color: warn, value: latest?.swap_total ? bytes(latest.swap_used) : undefined },
        ]}
      >
        <TimeSeries
          times={times}
          from={from}
          to={now}
          max={latest?.mem_total || undefined}
          format={bytes}
          series={[
            { label: "Used", color: accent2, values: shown.map((s) => s.mem_used) },
            { label: "Swap", color: warn, values: shown.map((s) => (s.swap_total ? s.swap_used : null)) },
          ]}
        />
      </ChartCard>
      <p className="row xs faint" style={{ gap: 6, alignItems: "flex-start" }}>
        <Activity className="i" style={{ flex: "none" }} /> Samples come from the agent with each heartbeat and are kept in memory for about an hour. Switch to History for the per-minute record.
      </p>
    </>
  );
}

function Volumes({ volumes, online }: { volumes: Volume[]; online: boolean }) {
  if (volumes.length === 0) return <p className="sm muted" style={{ padding: "14px 16px" }}>{online ? "Waiting for the agent to report its volumes…" : "No volumes reported while the agent is offline."}</p>;
  const sorted = [...volumes].sort((a, b) => a.mount_point.localeCompare(b.mount_point));
  const total = volumes.reduce((a, v) => a + v.total, 0);
  const used = volumes.reduce((a, v) => a + v.used, 0);
  return (
    <div className="tscroll">
      <table className="t">
        <thead>
          <tr>
            <th>Mount point</th>
            <th>Device</th>
            <th>File system</th>
            <th className="text-right">Total</th>
            <th className="text-right">Used</th>
            <th className="text-right">Available</th>
            <th>Used %</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((v) => {
            const p = pct(v.used, v.total);
            const tone = p > 90 ? "bg-bad" : p > 75 ? "bg-warn" : "bg-accent";
            return (
              <tr key={v.mount_point}>
                <td data-label="Mount point" className="mono nm">
                  {v.mount_point}
                </td>
                <td data-label="Device" className="mono xs muted trunc" style={{ maxWidth: 220 }} title={v.device}>
                  {v.device || "—"}
                </td>
                <td data-label="File system" className="xs muted">
                  {v.file_system || "—"}
                  {v.removable && " · removable"}
                </td>
                <td data-label="Total" className="mono text-right">{bytes(v.total)}</td>
                <td data-label="Used" className="mono text-right">{bytes(v.used)}</td>
                <td data-label="Available" className="mono text-right">{bytes(v.available)}</td>
                <td data-label="Used %">
                  <div className="row" style={{ minWidth: 140, gap: 8 }}>
                    <Meter value={p} bar={tone} className="h-1.5 flex-1" />
                    <span className={`mono xs ${p > 90 ? "t-bad" : p > 75 ? "t-warn" : "muted"}`} style={{ width: 44, textAlign: "right" }}>
                      {fmtPct(p)}
                    </span>
                  </div>
                </td>
              </tr>
            );
          })}
          {volumes.length > 1 && (
            <tr>
              <td colSpan={3}>
                <b>All volumes</b>
              </td>
              <td data-label="Total" className="mono text-right">{bytes(total)}</td>
              <td data-label="Used" className="mono text-right">{bytes(used)}</td>
              <td data-label="Available" className="mono text-right">{bytes(total - used)}</td>
              <td data-label="Used %" className="mono xs muted">{fmtPct(pct(used, total))}</td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}
