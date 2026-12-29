// The shared table's View pop-over (layout, density, columns) and the
// preferences it changes, remembered per table. Used by `datatable.tsx` only.
import { Check, Columns3, GripVertical, Info, Layers, List } from "lucide-react";
import { useState } from "react";

import { readJsonPref, writeJsonPref } from "../../app/prefs";
import type { Column } from "./datatable";
import { Pop } from "./forge";

/** What a table remembers. */
interface ViewPrefs {
  dense: boolean;
  grouped: boolean;
  size: number;
  hidden: string[];
  order: string[];
}

/** The preferences under `key`, over `init`; without a key they last as long as the table. */
export function useViewPrefs(key: string | undefined, init: ViewPrefs): [ViewPrefs, (p: Partial<ViewPrefs>) => void] {
  const [v, setV] = useState<ViewPrefs>(() => {
    if (!key) return init;
    const saved = readJsonPref<Partial<ViewPrefs> | null>(`forge.table.${key}`, null);
    return saved && typeof saved === "object" ? { ...init, ...saved } : init;
  });
  const set = (p: Partial<ViewPrefs>) =>
    setV((cur) => {
      const next = { ...cur, ...p };
      if (key) writeJsonPref(`forge.table.${key}`, next);
      return next;
    });
  return [v, set];
}

/** A column's name as text. */
export const plainHeader = <T,>(c: Column<T>) => c.label ?? (typeof c.header === "string" ? c.header : c.id);

/** The name a column is hidden under. Flat-only columns have their own, so that tables remembered from before show them. */
export const hideKey = (c: { id: string; flat?: boolean }) => (c.flat ? `flat:${c.id}` : c.id);

/** View pop-over: layout, density, and column visibility and order (order only in Flat layout). */
export function ViewMenu<T>({ columns: all, view, setView, grouped }: { columns: Column<T>[]; view: ViewPrefs; setView: (p: Partial<ViewPrefs>) => void; grouped: boolean }) {
  const [drag, setDrag] = useState<string | null>(null);
  const canOrder = !(grouped && view.grouped);
  const columns = canOrder ? all : all.filter((c) => !c.flat);
  const order = canOrder ? view.order.filter((id) => columns.some((c) => c.id === id)).concat(columns.filter((c) => !view.order.includes(c.id)).map((c) => c.id)) : columns.map((c) => c.id);
  const move = (id: string, to: number) => {
    const next = order.filter((x) => x !== id);
    next.splice(Math.max(0, Math.min(next.length, to)), 0, id);
    setView({ order: next });
  };
  const hidden = (id: string) => hideKey(columns.find((c) => c.id === id) ?? { id });
  const named = (id: string) => {
    const c = columns.find((x) => x.id === id);
    return c ? plainHeader(c) : id;
  };
  return (
    <Pop
      width={270}
      align="end"
      trigger={
        <button type="button" className="fbtn" title="View: layout, density, columns">
          <Columns3 className="i" />
          <span>View</span>
        </button>
      }
    >
      <div className="pop-h">
        <b>View</b>
      </div>
      <div className="pop-b">
        {grouped && (
          <div className="facet">
            <div className="facet-h">Layout</div>
            <div className="seg lay" style={{ width: "100%" }}>
              <button type="button" className={view.grouped ? "on" : ""} onClick={() => setView({ grouped: true })}>
                <Layers className="i" />
                <span>Nested</span>
              </button>
              <button type="button" className={view.grouped ? "" : "on"} onClick={() => setView({ grouped: false })}>
                <List className="i" />
                <span>Flat</span>
              </button>
            </div>
          </div>
        )}
        <div className="facet">
          <div className="facet-h">Density</div>
          <div className="seg" style={{ width: "100%" }}>
            <button type="button" className={view.dense ? "" : "on"} style={{ flex: 1 }} onClick={() => setView({ dense: false })}>
              Comfortable
            </button>
            <button type="button" className={view.dense ? "on" : ""} style={{ flex: 1 }} onClick={() => setView({ dense: true })}>
              Compact
            </button>
          </div>
        </div>
        <div className="facet">
          <div className="facet-h row">
            Columns
            <span className="grow" />
            {canOrder && order.some((id, i) => id !== columns[i]?.id) && (
              <button type="button" className="linkbtn xs" onClick={() => setView({ order: columns.map((c) => c.id) })}>
                Reset order
              </button>
            )}
          </div>
          {!canOrder && (
            <div className="colnote">
              <Info className="i" />
              Switch to <b>Flat</b> to reorder columns.
            </div>
          )}
          <div className={`collist ${canOrder ? "dragok" : ""}`}>
            {order.map((id, i) => (
              <div
                key={id}
                className={`colrow ${drag === id ? "dragging" : ""}`}
                draggable={canOrder}
                tabIndex={canOrder ? 0 : undefined}
                aria-label={canOrder ? `${named(id)}: drag, or Alt+arrow keys, to move` : undefined}
                onDragStart={() => setDrag(id)}
                onDragEnd={() => setDrag(null)}
                onDragOver={(e) => canOrder && drag && e.preventDefault()}
                onDrop={() => drag && drag !== id && move(drag, i)}
                onKeyDown={(e) => {
                  if (!canOrder || !e.altKey) return;
                  if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                    e.preventDefault();
                    move(id, e.key === "ArrowUp" ? i - 1 : i + 1);
                  }
                }}
              >
                {canOrder && (
                  <span className="grip" aria-hidden="true">
                    <GripVertical className="i" />
                  </span>
                )}
                <label className="cbx grow">
                  <input
                    type="checkbox"
                    checked={!view.hidden.includes(hidden(id))}
                    onChange={(e) => setView({ hidden: e.target.checked ? view.hidden.filter((x) => x !== hidden(id)) : [...view.hidden, hidden(id)] })}
                  />
                  <span className="box">
                    <Check className="i" />
                  </span>
                  {named(id)}
                </label>
              </div>
            ))}
          </div>
        </div>
      </div>
    </Pop>
  );
}

