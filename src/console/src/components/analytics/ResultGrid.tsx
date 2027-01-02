// The rows of a query as a small spreadsheet: click, drag or use the keyboard
// to select cells, whole rows or whole columns. Only the rows in view are in
// the page, so a large result stays quick.
import { type KeyboardEvent, type PointerEvent, useId, useMemo, useRef, useState } from "react";

import { type GridData, type GridPos, type GridRange, boundsOf, columnWidths, moveIn } from "../../lib/resultGrid";

const ROW = 24;
const HEAD = 26;
const HEIGHT = 400;
/** Rows kept above and below the ones in view. */
const SPARE = 8;
const PAGE = Math.floor((HEIGHT - HEAD) / ROW) - 1;

interface ResultGridProps {
  data: GridData;
  /** The engine's type of each column. */
  kinds: string[];
  range: GridRange | null;
  onRange: (r: GridRange | null) => void;
  onCopy: () => void;
  onMenu: (at: { x: number; y: number }) => void;
}

/** Rows and columns to move for a key; `null`: not a movement. */
function step(e: KeyboardEvent, size: { rows: number; cols: number }): [rows: number, cols: number] | null {
  const far = e.ctrlKey || e.metaKey;
  switch (e.key) {
    case "ArrowUp":
      return [far ? -size.rows : -1, 0];
    case "ArrowDown":
      return [far ? size.rows : 1, 0];
    case "ArrowLeft":
      return [0, far ? -size.cols : -1];
    case "ArrowRight":
      return [0, far ? size.cols : 1];
    case "PageUp":
      return [-PAGE, 0];
    case "PageDown":
      return [PAGE, 0];
    case "Home":
      return [far ? -size.rows : 0, -size.cols];
    case "End":
      return [far ? size.rows : 0, size.cols];
    default:
      return null;
  }
}

export function ResultGrid({ data, kinds, range, onRange, onCopy, onMenu }: ResultGridProps) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const drag = useRef<"cell" | "row" | "col" | null>(null);
  const [scroll, setScroll] = useState(0);
  const [widths, setWidths] = useState(() => columnWidths(data));
  const size = { rows: data.rows.length, cols: data.columns.length };
  const gutter = String(size.rows).length * 8 + 20;
  const sel = range && boundsOf(range);
  const columns = useMemo(() => `${gutter}px ${widths.map((w) => `${w}px`).join(" ")}`, [gutter, widths]);
  const first = Math.max(0, Math.floor(scroll / ROW) - SPARE);
  const last = Math.min(size.rows, Math.ceil((scroll + HEIGHT) / ROW) + SPARE);

  const lastPos: GridPos = { row: size.rows - 1, col: size.cols - 1 };
  const all = () => onRange({ from: { row: 0, col: 0 }, to: lastPos });

  /** Keeps a cell in view after a key moved to it. */
  const reveal = (p: GridPos) => {
    const el = box.current;
    if (!el) return;
    const top = p.row * ROW;
    const left = widths.slice(0, p.col).reduce((a, w) => a + w, 0);
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + ROW > el.scrollTop + el.clientHeight - HEAD) el.scrollTop = top + ROW + HEAD - el.clientHeight;
    if (left < el.scrollLeft) el.scrollLeft = left;
    else if (left + (widths[p.col] ?? 0) > el.scrollLeft + el.clientWidth - gutter) el.scrollLeft = left + (widths[p.col] ?? 0) + gutter - el.clientWidth;
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      all();
      return;
    }
    if (mod && e.key.toLowerCase() === "c" && range) {
      e.preventDefault();
      onCopy();
      return;
    }
    if (e.key === "Escape" && range) {
      e.stopPropagation();
      onRange(null);
      return;
    }
    const by = step(e, size);
    if (!by) return;
    e.preventDefault();
    const at = range ? moveIn(range.to, by[0], by[1], size) : { row: 0, col: 0 };
    onRange({ from: e.shiftKey && range ? range.from : at, to: at });
    reveal(at);
  };

  /** The cell, row number or column name under the pointer. */
  const hit = (e: PointerEvent): { kind: "cell" | "row" | "col" | "all"; row: number; col: number } | null => {
    const el = (e.target as Element).closest<HTMLElement>("[data-r]");
    if (!el) return null;
    const row = Number(el.dataset.r);
    const col = Number(el.dataset.c);
    return { kind: row < 0 ? (col < 0 ? "all" : "col") : col < 0 ? "row" : "cell", row, col };
  };

  /** Selects from `from` (or a new start) to what was hit. */
  const select = (kind: "cell" | "row" | "col", h: GridPos, from?: GridPos) => {
    if (kind === "cell") onRange({ from: from ?? h, to: h });
    else if (kind === "row") onRange({ from: { row: from?.row ?? h.row, col: 0 }, to: { row: h.row, col: lastPos.col } });
    else onRange({ from: { row: 0, col: from?.col ?? h.col }, to: { row: lastPos.row, col: h.col } });
  };

  const onPointerDown = (e: PointerEvent) => {
    const h = hit(e);
    if (!h) return;
    if (e.button !== 0) {
      // A right-click inside the selection keeps it; elsewhere it selects first.
      const inside = sel && (h.kind === "all" || ((h.row < 0 || (h.row >= sel.top && h.row <= sel.bottom)) && (h.col < 0 || (h.col >= sel.left && h.col <= sel.right))));
      if (inside) return;
    }
    if (h.kind === "all") {
      all();
      return;
    }
    // A finger scrolls; only a mouse or pen drags a selection.
    drag.current = e.button === 0 && e.pointerType !== "touch" ? h.kind : null;
    select(h.kind, h, e.shiftKey && range ? range.from : undefined);
  };

  const onPointerOver = (e: PointerEvent) => {
    const kind = drag.current;
    if (!kind || !range) return;
    if (!(e.buttons & 1)) {
      drag.current = null;
      return;
    }
    const h = hit(e);
    if (!h || (kind !== "col" && h.row < 0) || (kind !== "row" && h.col < 0)) return;
    select(kind, h, range.from);
  };

  const resize = (e: PointerEvent<HTMLSpanElement>, col: number) => {
    e.stopPropagation();
    e.preventDefault();
    const handle = e.currentTarget;
    const start = e.clientX - (widths[col] ?? 0);
    handle.setPointerCapture(e.pointerId);
    const move = (ev: globalThis.PointerEvent) => setWidths((w) => w.map((x, i) => (i === col ? Math.min(1200, Math.max(40, ev.clientX - start)) : x)));
    const stop = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", stop);
      handle.removeEventListener("pointercancel", stop);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", stop);
    handle.addEventListener("pointercancel", stop);
  };

  const inCol = (c: number) => !!sel && c >= sel.left && c <= sel.right;
  const inRow = (r: number) => !!sel && r >= sel.top && r <= sel.bottom;

  return (
    <div
      ref={box}
      className="rgrid"
      role="grid"
      tabIndex={0}
      aria-label="Query result"
      aria-multiselectable
      aria-rowcount={size.rows + 1}
      aria-colcount={size.cols}
      aria-activedescendant={range ? `${id}-${range.to.row}-${range.to.col}` : undefined}
      style={{ maxHeight: HEIGHT }}
      onScroll={(e) => setScroll(e.currentTarget.scrollTop)}
      onKeyDown={onKeyDown}
      onPointerDown={onPointerDown}
      onPointerOver={onPointerOver}
      onPointerUp={() => (drag.current = null)}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      <div className="rg-row rg-head" role="row" aria-rowindex={1} style={{ gridTemplateColumns: columns, height: HEAD }}>
        <div className="rg-n" data-r={-1} data-c={-1} title="Select everything" />
        {data.columns.map((name, c) => (
          <div key={c} role="columnheader" data-r={-1} data-c={c} className={inCol(c) ? "on" : undefined} title={`${name}${kinds[c] ? ` · ${kinds[c]}` : ""}`}>
            <span className="rg-t">{name}</span>
            <span className="rg-size" aria-hidden onPointerDown={(e) => resize(e, c)} />
          </div>
        ))}
      </div>
      <div style={{ height: first * ROW }} />
      {data.rows.slice(first, last).map((cells, i) => {
        const r = first + i;
        return (
          <div key={r} className="rg-row" role="row" aria-rowindex={r + 2} style={{ gridTemplateColumns: columns, height: ROW }}>
            <div className={`rg-n ${inRow(r) ? "on" : ""}`} data-r={r} data-c={-1} role="rowheader">
              {r + 1}
            </div>
            {data.columns.map((_, c) => {
              const v = cells[c] ?? null;
              const on = inRow(r) && inCol(c);
              const active = range?.to.row === r && range.to.col === c;
              return (
                <div key={c} id={`${id}-${r}-${c}`} role="gridcell" aria-selected={on} data-r={r} data-c={c} className={`${on ? "on" : ""} ${active ? "at" : ""}`}>
                  <span className="rg-t">{v === null ? <i>NULL</i> : v.slice(0, 400)}</span>
                </div>
              );
            })}
          </div>
        );
      })}
      <div style={{ height: (size.rows - last) * ROW }} />
    </div>
  );
}
