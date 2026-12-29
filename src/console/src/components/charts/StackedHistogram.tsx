import { ChevronDown, ChevronRight, ZoomOut } from "lucide-react";
import { type PointerEvent, type ReactNode, useId, useState } from "react";

import { readPref, writePref } from "../../app/prefs";
import { rangeLabel } from "../filters/TimeRange";
import { ErrorNote, time } from "../ui";

const nf = new Intl.NumberFormat();

/** One stacked series; `bar` is a background token class such as `bg-bad`. */
export interface HistogramSeries {
  key: string;
  label: string;
  bar: string;
}

export interface HistogramBucket {
  t: number;
  counts: Partial<Record<string, number>>;
}

/** Whether a chart is shown; remembered per browser (a convenience, so storage errors fall back to shown). */
function useChartShown(storageKey: string): [boolean, (v: boolean) => void] {
  const [shown, setShown] = useState(() => readPref(storageKey) !== "hidden");
  const set = (v: boolean) => {
    setShown(v);
    writePref(storageKey, v ? "shown" : "hidden");
  };
  return [shown, set];
}

const DAY = 86_400_000;
const compact = new Intl.NumberFormat(undefined, { notation: "compact" });

/** Labels under the chart: how far along each is, in percent, and its time. */
function ticks(from: number, to: number): { at: number; label: string }[] {
  const span = to - from;
  const parts: Intl.DateTimeFormatOptions =
    span <= 1.5 * DAY ? { hour: "2-digit", minute: "2-digit" } : span <= 4 * DAY ? { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" } : { month: "short", day: "numeric" };
  const fmt = new Intl.DateTimeFormat(undefined, { ...parts, hour12: false });
  return [0, 25, 50, 75, 100].map((at) => ({ at, label: fmt.format(from + (span * at) / 100) }));
}

/** The bars dragged over, from the one the pointer went down on. */
interface Drag {
  start: number;
  end: number;
}

/** Picks a range of `count` bars by dragging. A press that stays on one bar is left to that bar's click. */
function useBarDrag(count: number, onPick: (first: number, last: number) => void) {
  const [drag, setDrag] = useState<Drag>();
  const barAt = (e: PointerEvent<HTMLElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    return Math.min(count - 1, Math.max(0, Math.floor(((e.clientX - box.left) / Math.max(1, box.width)) * count)));
  };
  const range = drag && drag.start !== drag.end ? { first: Math.min(drag.start, drag.end), last: Math.max(drag.start, drag.end) } : undefined;
  return {
    range,
    handlers: {
      onPointerDown: (e: PointerEvent<HTMLElement>) => {
        if (e.button === 0 && e.isPrimary) setDrag({ start: barAt(e), end: barAt(e) });
      },
      onPointerMove: (e: PointerEvent<HTMLElement>) => {
        if (!drag) return;
        // The button was let go outside the window.
        if (e.buttons === 0) return setDrag(undefined);
        const end = barAt(e);
        if (end === drag.end) return;
        // Only now: a captured pointer would take the click from the bar.
        e.currentTarget.setPointerCapture(e.pointerId);
        setDrag({ ...drag, end });
      },
      onPointerUp: () => {
        setDrag(undefined);
        if (range) onPick(range.first, range.last);
      },
      onPointerCancel: () => setDrag(undefined),
    },
  };
}

/**
 * Counts per time bucket as stacked bars, under a header with the total and
 * the window that also hides them (remembered in `storageKey`). Series stack
 * bottom-up in the given order.
 */
export function StackedHistogram({
  storageKey,
  series,
  buckets,
  from,
  to,
  loading,
  error,
  noun = "events",
  empty,
  total: totalOverride,
  legend,
  onPick,
  onReset,
}: {
  storageKey: string;
  series: readonly HistogramSeries[];
  buckets: HistogramBucket[];
  from?: number;
  to?: number;
  loading: boolean;
  error?: unknown;
  noun?: string;
  /** Replaces the bars with a note, for example when the server has no histogram. */
  empty?: ReactNode;
  /** The count in the header; defaults to the sum of the buckets. */
  total?: number;
  /** At the right of the header, for example what each colour means. */
  legend?: ReactNode;
  /** Makes each bar a button that picks its slice of time; dragging over bars picks all of them. */
  onPick?: (from: number, to: number) => void;
  /** Shows "Reset zoom" beside the window. */
  onReset?: () => void;
}) {
  const [shown, setShown] = useChartShown(storageKey);
  const id = useId();
  const step = buckets.length > 1 ? buckets[1]!.t - buckets[0]!.t : (to ?? 0) - (from ?? 0);
  const slice = (first: number, last: number) => ({ from: buckets[first]?.t ?? 0, to: (buckets[last]?.t ?? 0) + step });
  const { range, handlers } = useBarDrag(buckets.length, (first, last) => {
    const s = slice(first, last);
    onPick?.(s.from, s.to);
  });
  const dragged = range && slice(range.first, range.last);
  if (error) return <ErrorNote error={error} />;
  const totals = buckets.map((b) => series.reduce((s, x) => s + (b.counts[x.key] ?? 0), 0));
  const max = Math.max(1, ...totals);
  const total = totalOverride ?? totals.reduce((a, b) => a + b, 0);
  const quiet = loading || !!empty || buckets.length === 0;
  return (
    <div className="shist">
      <div className="shist-h">
        <button type="button" className="shist-t" aria-expanded={shown} aria-controls={id} title={shown ? "Hide the chart" : "Show the chart"} onClick={() => setShown(!shown)}>
          {shown ? <ChevronDown aria-hidden /> : <ChevronRight aria-hidden />}
          <b>{loading ? "…" : nf.format(total)}</b> {noun}
        </button>
        <span className={`shist-w ${dragged ? "on" : ""}`}>{dragged ? rangeLabel(dragged.from, dragged.to) : rangeLabel(from, to)}</span>
        {onReset && (
          <button type="button" className="shist-r" title="Back to the time range before zooming" onClick={onReset}>
            <ZoomOut aria-hidden /> Reset zoom
          </button>
        )}
        {legend}
      </div>
      {shown && (
        <div id={id}>
          <div className="shist-p">
            {!quiet && (
              <span className="shist-m" aria-hidden>
                {compact.format(max)}
              </span>
            )}
            <div className={`shist-b ${onPick && !quiet ? "zoomable" : ""}`} {...(onPick && !quiet ? handlers : {})} aria-label={`${noun} per interval by ${series.map((s) => s.label).join(", ")}`} role={onPick ? "group" : "img"}>
              {empty ? (
                <div className="shist-e">{empty}</div>
              ) : loading ? (
                Array.from({ length: 48 }, (_, i) => <i key={i} className="load" />)
              ) : buckets.length === 0 ? (
                <div className="shist-e">No {noun} in this window</div>
              ) : (
                buckets.map((b, i) => {
                  const Bar = onPick ? "button" : "div";
                  const n = totals[i] ?? 0;
                  const pick = onPick && { type: "button" as const, onClick: () => onPick(b.t, b.t + step), "aria-label": `Show ${time(b.t)}, ${nf.format(n)} ${noun}` };
                  const parts = series.filter((s) => b.counts[s.key]);
                  return (
                    <Bar key={b.t} {...pick} className={`shist-c ${range && i >= range.first && i <= range.last ? "sel" : ""}`} title={`${time(b.t)}\n${parts.map((s) => `${s.label}: ${nf.format(b.counts[s.key] ?? 0)}`).join("\n") || `No ${noun}`}`}>
                      {/* A few events next to thousands still show: 3 px at least. */}
                      {n > 0 && (
                        <span className="shist-s" style={{ height: `max(3px, ${(n / max) * 100}%)` }}>
                          {parts.map((s) => (
                            <span key={s.key} className={s.bar} style={{ flexGrow: b.counts[s.key] }} />
                          ))}
                        </span>
                      )}
                    </Bar>
                  );
                })
              )}
            </div>
          </div>
          {!quiet && from && to ? (
            <div className="shist-x" aria-hidden>
              {ticks(from, to).map((t) => (
                <span key={t.at} style={{ left: `${t.at}%` }}>
                  {t.label}
                </span>
              ))}
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
