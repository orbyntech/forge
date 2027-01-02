import { Check } from "lucide-react";
import { useState } from "react";

import { type DataStoreView, type StoreHistory, useClearHistory, useHistoryCounts } from "../../api/datastore";
import { errorText, useToast } from "../../app/toast";
import { bytes, Confirm } from "../ui";
import { CLEARING, colorOf, entriesText, inOrder, isClearable, LABEL, nothingText, roomOf } from "./areas";

const AGES = [
  { days: 7, label: "7 days" },
  { days: 30, label: "30 days" },
  { days: 90, label: "90 days" },
  { days: 180, label: "180 days" },
  { days: 365, label: "1 year" },
];

/** Pick an age and what to clear, see how much room that frees, and clear it in one go. */
export function CleanUp({ view }: { view: DataStoreView }) {
  const [days, setDays] = useState(90);
  const [skipped, setSkipped] = useState<ReadonlySet<StoreHistory>>(new Set());
  const [asking, setAsking] = useState(false);
  /** What is being cleared now. */
  const [current, setCurrent] = useState<StoreHistory | null>(null);
  const clear = useClearHistory();
  const toast = useToast();
  const areas = inOrder(view).filter(isClearable);
  const counts = useHistoryCounts(
    areas.map((a) => a.area),
    days,
  );
  const rows = areas.map((a, i) => {
    const entries = counts[i]?.data?.entries;
    return { a, entries, error: counts[i]?.error, room: roomOf(a, entries ?? 0), on: !!entries && !skipped.has(a.area) };
  });
  const picked = rows.filter((r) => r.on);
  const room = picked.reduce((n, r) => n + r.room, 0);
  const age = AGES.find((a) => a.days === days)?.label ?? `${days} days`;

  const toggle = (what: StoreHistory) =>
    setSkipped((s) => {
      const next = new Set(s);
      if (!next.delete(what)) next.add(what);
      return next;
    });

  const run = async () => {
    let removed = 0;
    try {
      for (const { a } of picked) {
        setCurrent(a.area);
        // One request deletes a limited number of entries.
        let more = true;
        while (more) {
          const r = await clear.mutateAsync({ what: a.area, days });
          removed += r.removed;
          more = r.more && r.removed > 0;
        }
      }
      toast(`Deleted ${removed.toLocaleString("en-US")} ${removed === 1 ? "entry" : "entries"}`);
      setAsking(false);
    } catch (e) {
      const before = removed ? ` ${removed.toLocaleString("en-US")} entries were deleted before that.` : "";
      toast(`${errorText(e)}${before}`, "error");
    } finally {
      setCurrent(null);
    }
  };

  return (
    <section className="card overflow-hidden" aria-label="Clean up old history">
      <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
        <div>
          <h2 className="text-base font-semibold">Clean up old history</h2>
          <p className="mt-0.5 text-muted">Delete what is older than the age you pick. Forge keeps what it still needs.</p>
        </div>
        <div className="seg" role="group" aria-label="Delete what is older than">
          {AGES.map((a) => (
            <button key={a.days} type="button" className={a.days === days ? "on" : ""} aria-pressed={a.days === days} onClick={() => setDays(a.days)}>
              {a.label}
            </button>
          ))}
        </div>
      </div>
      <ul>
        {rows.map(({ a, entries, error, room: r, on }) => (
          <li key={a.area} className="border-t border-line">
            <button
              type="button"
              role="checkbox"
              aria-checked={on}
              disabled={!entries}
              title={CLEARING[a.area].stays}
              onClick={() => toggle(a.area)}
              className="flex w-full items-center gap-3 px-5 py-3 text-left transition enabled:hover:bg-panel-2 disabled:cursor-default"
            >
              <span
                className={`grid size-[18px] shrink-0 place-items-center rounded-[5px] border ${on ? "border-accent bg-accent text-panel" : "border-line-strong"} ${entries ? "" : "opacity-40"}`}
              >
                {on && <Check className="size-3.5" strokeWidth={3} />}
              </span>
              <span aria-hidden className="size-2.5 shrink-0 rounded-[3px]" style={{ background: colorOf(a.area) }} />
              <span className="min-w-0 grow">
                <span className={`block font-medium ${entries ? "" : "text-muted"}`}>{LABEL[a.area]}</span>
                <span className="block text-xs text-muted">
                  {error ? <span className="text-bad">{errorText(error)}</span> : entries === undefined ? "Counting…" : entries ? entriesText(a.area, entries) : nothingText(a, days)}
                </span>
              </span>
              <span className="shrink-0 text-right">
                <span className={`block font-semibold tabular-nums ${r ? "" : "text-faint"}`}>{r ? `≈ ${bytes(r)}` : "—"}</span>
                <span className="block text-2xs text-muted">of {bytes(a.bytes)}</span>
              </span>
            </button>
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-line bg-panel-2 px-5 py-3">
        <span aria-live="polite">
          {picked.length ? (
            <>
              <b className="text-lg">≈ {bytes(room)}</b> <span className="text-muted">will be freed</span>
            </>
          ) : (
            <span className="text-muted">Nothing selected</span>
          )}
        </span>
        <button type="button" className="btn danger" disabled={!picked.length} onClick={() => setAsking(true)}>
          Delete old history…
        </button>
      </div>
      <Confirm
        open={asking}
        onOpenChange={(o) => !current && setAsking(o)}
        title={`Delete history older than ${age}?`}
        busy={!!current}
        confirmLabel={current ? `Deleting ${LABEL[current].toLowerCase()}…` : "Delete"}
        onConfirm={() => void run()}
        body={
          <>
            <ul className="mb-3 space-y-2">
              {picked.map(({ a, entries }) => (
                <li key={a.area}>
                  <span className="font-medium text-fg">{entriesText(a.area, entries ?? 0)}</span>
                  <span className="block text-xs">{CLEARING[a.area].stays}</span>
                </li>
              ))}
            </ul>
            <p>
              This cannot be undone.
              {view.engine === "sqlite" && " The file keeps its size until you compact it; new data fills the free room first."}
            </p>
          </>
        }
      />
    </section>
  );
}
