// Task manager › Performance: per-core CPU, the CPU, memory and network charts
// over the live window, a memory and swap breakdown, and the disks. Disk
// read/write rates, per-interface rates, cache/buffers and pressure stall
// information are not reported by the agent, so they are named, not drawn.
import type { MetricSample, Volume } from "../../../api/hooks";
import type { ProcessSnapshot } from "../../../api/processes";
import { bytes, bytesRate } from "../../../lib/format";
import { TimeSeries, fmtPct } from "../../charts/TimeSeries";
import { Meter } from "../../ui";
import { Card } from "../../ui/forge";

const WINDOW = 5 * 60_000;
const pct = (a: number, b: number) => (b > 0 ? (a / b) * 100 : 0);
const tone = (p: number) => (p > 90 ? "bg-bad" : p > 75 ? "bg-warn" : "bg-accent");

/** The Performance view. */
export function Performance({ summary, samples, volumes }: { summary: ProcessSnapshot["summary"] | undefined; samples: MetricSample[]; volumes: Volume[] }) {
  const now = samples.length ? Math.max(Date.now(), samples[samples.length - 1]?.t ?? 0) : Date.now();
  const from = now - WINDOW;
  const shown = samples.filter((s) => s.t >= from);
  const times = shown.map((s) => s.t);
  const cores = summary?.cpus ?? [];
  const memUsed = summary?.mem_used ?? 0;
  const memTotal = summary?.mem_total ?? 0;

  return (
    <div className="grid g2" style={{ alignItems: "start" }}>
      <Card title="CPU" aside={<span className="xs faint">{summary ? `${fmtPct(summary.cpu_total)} · ${cores.length} cores` : "—"}</span>}>
        <TimeSeries times={times} from={from} to={now} max={100} format={fmtPct} series={[{ label: "CPU", color: "var(--color-accent)", values: shown.map((s) => s.cpu) }]} />
        {cores.length > 0 && (
          <div className="tm-coregrid mt">
            {cores.map((c, i) => (
              <div key={i} className="tm-cg">
                <div className="row xs">
                  <span className="muted grow">core {i}</span>
                  <span className="mono">{fmtPct(c)}</span>
                </div>
                <Meter value={c} bar={tone(c)} className="mt-1 h-1.5" />
              </div>
            ))}
          </div>
        )}
      </Card>

      <Card title="Memory" aside={<span className="xs faint">{memTotal ? `${bytes(memUsed)} of ${bytes(memTotal)}` : "—"}</span>}>
        <TimeSeries times={times} from={from} to={now} max={memTotal || undefined} format={bytes} series={[{ label: "Used", color: "var(--color-accent-2)", values: shown.map((s) => s.mem_used) }]} />
        <div className="mt col" style={{ gap: 8 }}>
          <div>
            <div className="row xs">
              <span className="muted grow">In use</span>
              <span className="mono">{memTotal ? `${bytes(memUsed)} · ${fmtPct(pct(memUsed, memTotal))}` : "—"}</span>
            </div>
            <Meter value={pct(memUsed, memTotal)} bar={tone(pct(memUsed, memTotal))} className="mt-1 h-2" />
            <div className="xs faint mt-1">Free {memTotal ? bytes(Math.max(0, memTotal - memUsed)) : "—"} · cache and buffers are not reported</div>
          </div>
          <div>
            <div className="row xs">
              <span className="muted grow">{summary?.os === "windows" ? "Page file" : "Swap"}</span>
              <span className="mono">{summary?.swap_total ? `${bytes(summary.swap_used)} of ${bytes(summary.swap_total)}` : "none"}</span>
            </div>
            {!!summary?.swap_total && <Meter value={pct(summary.swap_used, summary.swap_total)} bar={tone(pct(summary.swap_used, summary.swap_total))} className="mt-1 h-2" />}
          </div>
        </div>
      </Card>

      <Card title="Network" aside={<span className="xs faint">all interfaces</span>}>
        <TimeSeries
          times={times}
          from={from}
          to={now}
          format={bytesRate}
          series={[
            { label: "↓ In", color: "var(--color-accent)", values: shown.map((s) => s.rx) },
            { label: "↑ Out", color: "var(--color-accent-2)", values: shown.map((s) => s.tx) },
          ]}
        />
        <p className="xs faint mt">Rates per interface are not reported by the agent.</p>
      </Card>

      <Card title="Disks" aside={<span className="xs faint">read/write rates not reported</span>} flush>
        {volumes.length === 0 ? (
          <p className="sm muted" style={{ padding: "14px 16px" }}>
            Waiting for the agent to report its volumes…
          </p>
        ) : (
          <div className="tscroll">
            <table className="t">
              <thead>
                <tr>
                  <th>Mount</th>
                  <th>Device</th>
                  <th>Used</th>
                </tr>
              </thead>
              <tbody>
                {[...volumes]
                  .sort((a, b) => a.mount_point.localeCompare(b.mount_point))
                  .map((v) => {
                    const p = pct(v.used, v.total);
                    return (
                      <tr key={v.mount_point}>
                        <td data-label="Mount" className="mono nm">
                          {v.mount_point}
                        </td>
                        <td data-label="Device" className="mono xs muted trunc" style={{ maxWidth: 160 }} title={v.device}>
                          {v.device || "—"}
                        </td>
                        <td data-label="Used">
                          <div className="row" style={{ minWidth: 150, gap: 8 }}>
                            <Meter value={p} bar={tone(p)} className="h-1.5 flex-1" />
                            <span className="mono xs" title={`${bytes(v.used)} of ${bytes(v.total)}`}>
                              {fmtPct(p)}
                            </span>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
              </tbody>
            </table>
          </div>
        )}
      </Card>
      <p className="xs faint" style={{ gridColumn: "1 / -1" }}>
        Pressure stall information (CPU, memory, I/O) is not reported by the agent yet.
      </p>
    </div>
  );
}
