// The most frequent values of one name in the events the page shows.
import { useState } from "react";

import { type LogFilter, useTopValues } from "../../api/logs";
import { equals } from "../../lib/logQuery";
import { ErrorNote, Skeleton } from "../ui";
import { Pop } from "../ui/forge";

const nf = new Intl.NumberFormat();
const events = (n: number) => `${nf.format(n)} ${n === 1 ? "event" : "events"}`;

/** `value` with the type the event's own value has, so the condition is written like the others. */
function typed(value: string, sample: unknown): unknown {
  if (typeof sample === "number" && String(Number(value)) === value) return Number(value);
  if (typeof sample === "boolean" && /^(true|false)$/.test(value)) return value === "true";
  return value;
}

/** "top values": a list with a count and a share for each, to filter by or hide. */
export function TopValues({ name, sample, filter, onAdd }: { name: string; sample: unknown; filter: LogFilter; onAdd: (condition: string) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <Pop
      width={380}
      open={open}
      onOpenChange={setOpen}
      trigger={
        <button type="button" className="linkbtn xs" title={`The most frequent values of ${name} in these events`}>
          top values
        </button>
      }
    >
      <List
        name={name}
        sample={sample}
        filter={filter}
        onAdd={(c) => {
          setOpen(false);
          onAdd(c);
        }}
      />
    </Pop>
  );
}

function List({ name, sample, filter, onAdd }: { name: string; sample: unknown; filter: LogFilter; onAdd: (condition: string) => void }) {
  const top = useTopValues(filter, name);
  if (top.isPending) return <Skeleton rows={5} />;
  if (top.isError) return <ErrorNote error={top.error} />;
  const { values, distinct, missing } = top.data;
  const most = Math.max(1, ...values.map((v) => v.count));
  return (
    <div className="topv">
      <div className="topv-h">
        <b>{name}</b>
        <span>
          {nf.format(distinct)} {distinct === 1 ? "value" : "values"} in {events(top.data.events)}
        </span>
      </div>
      <ul>
        {values.map((v) => {
          const same = equals(name, typed(v.value, sample));
          const share = (v.count / Math.max(1, top.data.events)) * 100;
          return (
            <li key={v.value}>
              <span className="topv-bar" style={{ width: `${(v.count / most) * 100}%` }} />
              {v.cut ? (
                <span className="topv-v" title="Too long to filter by">
                  {v.value}…
                </span>
              ) : (
                <button type="button" className="topv-v" title={`Only events like this: ${same}`} onClick={() => onAdd(same)}>
                  {v.value || "(empty)"}
                </button>
              )}
              {!v.cut && (
                <button type="button" className="linkbtn xs topv-n" aria-label={`Hide ${v.value || "empty values"}`} title={`Without events like this: NOT ${same}`} onClick={() => onAdd(`NOT ${same}`)}>
                  ≠ hide
                </button>
              )}
              <span className="topv-c" title={`${share.toFixed(1)}% of the events that have it`}>
                {nf.format(v.count)}
              </span>
            </li>
          );
        })}
      </ul>
      <div className="topv-f">
        {distinct > values.length && <span>The {values.length} most frequent.</span>} {missing > 0 && <span>{events(missing)} without it.</span>}
      </div>
    </div>
  );
}
