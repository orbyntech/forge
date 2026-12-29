// The level pills, each with its count in the window.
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
      <span className="faint xs">Level</span>
      <div className="lvseg">
        {LOG_LEVELS.map((l) => {
          const n = histogram ? counts[l] : undefined;
          return (
            <button key={l} type="button" className={on.has(l) ? "on" : ""} aria-pressed={on.has(l)} onClick={() => toggle(l)} title={`${on.has(l) ? "Hide" : "Show only"} ${l}${n !== undefined ? ` (${nf.format(n)} in the window)` : ""}`}>
              <span className={`ldot ${LEVEL[l].cls}`} />
              <span className="lname">{l}</span>
              <span className="lshort">{LEVEL[l].short}</span>
              <span className="c">{n === undefined ? "—" : nf.format(n)}</span>
            </button>
          );
        })}
      </div>
      {on.size > 0 && (
        <button type="button" className="linkbtn" onClick={() => onChange({ ...filter, levels: undefined })}>
          All levels
        </button>
      )}
    </div>
  );
}
