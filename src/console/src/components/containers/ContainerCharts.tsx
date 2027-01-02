import { Link } from "@tanstack/react-router";
import { Activity, CircleOff } from "lucide-react";
import { useState } from "react";

import { analyticsUnavailable } from "../../api/analytics";
import { useContainerMetrics, type ContainerSeries } from "../../api/containerTelemetry";
import { TimeSeries, fmtPct, type Series } from "../charts/TimeSeries";
import { bytes, bytesRate } from "../../lib/format";
import { ErrorNote, Segmented, Skeleton, ago, time } from "../ui";
import { Card, FEmpty } from "../ui/forge";

const WINDOWS = [
  { id: "1", label: "1 h" },
  { id: "6", label: "6 h" },
  { id: "24", label: "24 h" },
  { id: "168", label: "7 d" },
] as const;
type WindowId = (typeof WINDOWS)[number]["id"];

/** Line colours from the theme tokens, one per container. */
const COLORS = ["var(--color-accent)", "var(--color-ok)", "var(--color-warn)", "var(--color-level-service)", "var(--color-level-cluster)", "var(--color-level-env)", "var(--color-bad)", "var(--color-level-node)"];
/** Containers drawn on the node view; the rest are listed as "+n more". */
const MAX_LINES = COLORS.length;

function Chart({ title, legend = [], children }: { title: string; legend?: { label: string; color: string; value?: string }[]; children: React.ReactNode }) {
  return (
    <section className="ct-hist">
      <header className="ct-hist-h">
        <b>{title}</b>
        {legend.map((l) => (
          <span key={l.label} title={l.value ? `${l.label}: ${l.value}` : l.label}>
            <i style={{ background: l.color }} aria-hidden />
            {l.label && <span className="trunc" style={{ maxWidth: 170 }}>{l.label}</span>}
            {l.value && <span className="mono">{l.value}</span>}
          </span>
        ))}
      </header>
      {children}
    </section>
  );
}

/** Without a sample for this long before the window's end, a container no longer runs. */
const ENDED_MS = 5 * 60_000;

/** The one key to all three charts: each container's colour and its latest figures. Pointing at a row brings out its lines. */
function Keys({ server, rows, to, color, onFocus }: { server: string; rows: ContainerSeries[]; to: number; color: (i: number) => string; onFocus: (i: number | undefined) => void }) {
  return (
    <table className="ct-keys">
      <thead>
        <tr>
          <th>Container</th>
          <th className="num">CPU</th>
          <th className="num">Memory</th>
          <th className="num">Network</th>
        </tr>
      </thead>
      <tbody onPointerLeave={() => onFocus(undefined)}>
        {rows.map((c, i) => {
          const p = c.points[c.points.length - 1];
          const ended = !p || to - p.t > ENDED_MS;
          return (
            <tr key={c.container_name} onPointerEnter={() => onFocus(i)}>
              <td>
                <span className="nm">
                  <i style={{ background: color(i) }} aria-hidden />
                  {ended ? (
                    <span className="mono trunc muted" title={c.container_name}>{c.container_name}</span>
                  ) : (
                    <Link to="/nodes/$nodeId/containers/$containerId" params={{ nodeId: server, containerId: c.container_name }} className="mono trunc" title={c.container_name} onFocus={() => onFocus(i)} onBlur={() => onFocus(undefined)}>
                      {c.container_name}
                    </Link>
                  )}
                </span>
              </td>
              {ended ? (
                <td colSpan={3} className="num faint" title={p && time(p.t)}>
                  {p ? `last sample ${ago(p.t)}` : "no samples"}
                </td>
              ) : (
                <>
                  <td className="num mono">{fmtPct(p.cpu_avg)}</td>
                  <td className="num mono">{bytes(p.mem_used)}</td>
                  <td className="num mono">{bytesRate(p.rx + p.tx)}</td>
                </>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** Points of every series on one shared time axis; missing minutes are gaps. */
function align(list: ContainerSeries[]) {
  const times = [...new Set(list.flatMap((c) => c.points.map((p) => p.t)))].sort((a, b) => a - b);
  const at = list.map((c) => new Map(c.points.map((p) => [p.t, p])));
  return { times, at };
}

const avg = (c: ContainerSeries) => (c.points.length ? c.points.reduce((n, p) => n + p.cpu_avg, 0) / c.points.length : 0);

/**
 * CPU, memory and network history of a node's containers (`name` unset, one
 * line per container, busiest first) or of one container. Data comes from
 * the analytics database, written once a minute by the node.
 */
export function ContainerCharts({ server, name }: { server: string; name?: string }) {
  const [win, setWin] = useState<WindowId>("6");
  const [focus, setFocus] = useState<number>();
  const q = useContainerMetrics(server, name, Number(win));
  const off = analyticsUnavailable(q.error);
  const frame = (body: React.ReactNode) => (
    <Card
      title={name ? "Resource history" : "Containers"}
      icon={<span className="hd-ic"><Activity className="i" /></span>}
      aside={
        <>
          {q.data && <span className="xs faint">{q.data.resolution === "hour" ? "hourly" : "per minute"}</span>}
          <Segmented label="Window" value={win} options={WINDOWS} onChange={setWin} />
        </>
      }
    >
      {body}
    </Card>
  );
  if (q.isPending) return frame(<Skeleton rows={4} />);
  if (off)
    return frame(
      <FEmpty icon={<CircleOff className="i" />} title="Container history is not available">
        {off} Turn analytics on in <Link to="/settings">Settings</Link> to keep container metrics.
      </FEmpty>,
    );
  if (q.isError) return frame(<ErrorNote error={q.error} />);

  const all = [...q.data.containers].filter((c) => c.points.length).sort((a, b) => avg(b) - avg(a));
  if (all.length === 0)
    return frame(
      <p className="sm muted" style={{ margin: 0 }}>
        No container metrics in this window. The node sends them once a minute while container collection is on (node <b>Details</b> → Container telemetry).
      </p>,
    );
  const shown = all.slice(0, MAX_LINES);
  const { times, at } = align(shown);
  const from = q.data.from || times[0] || 0;
  const to = q.data.to || times[times.length - 1] || 0;
  const color = (i: number) => COLORS[i % COLORS.length] ?? "var(--color-accent)";
  const last = (c: ContainerSeries) => c.points[c.points.length - 1];
  const series = (pick: (p: ContainerSeries["points"][number]) => number, label?: (c: ContainerSeries) => string): Series[] =>
    shown.map((c, i) => ({ label: label?.(c) ?? c.container_name, color: color(i), values: times.map((t) => { const p = at[i]?.get(t); return p ? pick(p) : null; }) }));
  const single = shown.length === 1 ? shown[0] : undefined;
  // Several containers share the table below the charts instead.
  const legend = (fmt: (c: ContainerSeries) => string) => (single ? [{ label: "", color: color(0), value: fmt(single) }] : []);
  const memLimit = single ? last(single)?.mem_limit : undefined;

  return frame(
    <>
      <div className="ct-hists">
        <Chart title="CPU" legend={legend((c) => fmtPct(last(c)?.cpu_avg ?? 0))}>
          <TimeSeries times={times} from={from} to={to} height={140} format={fmtPct} focus={focus} series={series((p) => p.cpu_avg)} />
        </Chart>
        <Chart title="Memory" legend={legend((c) => bytes(last(c)?.mem_used ?? 0))}>
          <TimeSeries times={times} from={from} to={to} height={140} max={memLimit || undefined} format={bytes} focus={focus} series={series((p) => p.mem_used)} />
        </Chart>
        {single ? (
          <Chart
            title="Network"
            legend={[
              { label: "↓ in", color: color(0), value: bytesRate(last(single)?.rx ?? 0) },
              { label: "↑ out", color: color(1), value: bytesRate(last(single)?.tx ?? 0) },
            ]}
          >
            <TimeSeries
              times={times}
              from={from}
              to={to}
              height={140}
              format={bytesRate}
              series={[
                { label: "In", color: color(0), values: times.map((t) => at[0]?.get(t)?.rx ?? null) },
                { label: "Out", color: color(1), values: times.map((t) => at[0]?.get(t)?.tx ?? null) },
              ]}
            />
          </Chart>
        ) : (
          <Chart title="Network (↓ in + ↑ out)">
            <TimeSeries times={times} from={from} to={to} height={140} format={bytesRate} focus={focus} series={series((p) => p.rx + p.tx)} />
          </Chart>
        )}
      </div>
      {!single && <Keys server={server} rows={shown} to={to} color={color} onFocus={setFocus} />}
      {all.length > shown.length && <p className="mt-1 text-2xs text-faint">Showing the {shown.length} busiest of {all.length} containers.</p>}
      {single && (last(single)?.restarts ?? 0) > 0 && <p className="mt-1 text-2xs text-warn">Restarted {last(single)?.restarts} times (Docker restart count).</p>}
    </>,
  );
}
