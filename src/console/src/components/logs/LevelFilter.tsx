// The levels, each with its count in the window: the legend of the chart, and the filter.
import { useMemo } from "react";

import { LOG_LEVELS, type LogFilter, type LogHistogram, type LogLevel } from "../../api/logs";
import { LEVEL } from "./levels";

const nf = new Intl.NumberFormat();

export function LevelFilter({ filter, onChange, histogram }: { filter: LogFilter; onChange: (f: LogFilter) => void; histogram?: LogHistogram }) {
  const counts = useMemo(() => {
    const c: Partial<Record<LogLevel, number>> = {};
    for (const b of histogram?.buckets ?? []) for (const l of LOG_LEVELS) c[l] = (c[l] ?? 0) + (b.counts?.[l] ?? 0);
    return c;
  }, [histogram]);
  const on = new Set(filter.levels ?? []);
  const toggle = (l: LogLevel) => {
    const next = new Set(on);
    if (next.has(l)) next.delete(l);
    else next.add(l);
    onChange({ ...filter, levels: LOG_LEVELS.filter((x) => next.has(x)) });
  };
  return (
    <div className="seq-lv" role="group" aria-label="Levels">
        {LOG_LEVELS.map((l) => {
          // With a level filter, the server counts only the chosen levels.
          const n = histogram && (!on.size || on.has(l)) ? counts[l] : undefined;
          return (
            <button key={l} type="button" className={`lvb ${on.has(l) ? "on" : on.size || n === 0 ? "dim" : ""}`} aria-pressed={on.has(l)} onClick={() => toggle(l)} title={`${on.has(l) ? "Hide" : "Show only"} ${l}${n !== undefined ? ` (${nf.format(n)} in the window)` : ""}`}>
              <span className={`ldot ${LEVEL[l].cls}`} />
              <span className="lname">{l}</span>
              <span className="lshort">{LEVEL[l].short}</span>
              {n !== undefined && <span className="c">{nf.format(n)}</span>}
            </button>
          );
        })}
      {on.size > 0 && (
        <button type="button" className="linkbtn" onClick={() => onChange({ ...filter, levels: undefined })}>
          All levels
        </button>
      )}
    </div>
  );
}
