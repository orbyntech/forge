// The redesign's one table component (design/plans/mockups/_components.md,
// "Tables"): search (`/` focuses it), status pills with counts, a Filters
// pop-over with multi-select facets shown as removable tokens, a View pop-over
// (nested or flat layout, density, column visibility and order), sortable
// columns, pagination (10, 25, 50) and collapsible nested groups. On phones the
// rows turn into cards (CSS, from each cell's data-label).
import { Check, ChevronDown, ChevronLeft, ChevronRight, Filter, Info, Layers, Search, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

import { errorText } from "../../lib/errors";
import { ViewMenu, plainHeader, useViewPrefs } from "./datatable-view";
import { Pop, toneOf, type FTone } from "./forge";

/** One column. `sort` gives the value to sort by; no `sort`, not sortable. */
export interface Column<T> {
  id: string;
  header: ReactNode;
  /** Card label on phones and the View menu name, when `header` is not text. */
  label?: string;
  cell: (row: T) => ReactNode;
  sort?: (row: T) => string | number;
  width?: string;
  /** Hidden until the user turns it on in View. */
  hidden?: boolean;
  /** Right-aligned (numbers, row actions). */
  right?: boolean;
}

/** A multi-select filter. `get` returns one value (or none) per row. */
interface Facet<T> {
  label: string;
  get: (row: T) => string | null | undefined;
}

/** One nesting level (e.g. project, then environment). */
export interface GroupLevel<T> {
  label: string;
  get: (row: T) => string;
  render: (key: string, rows: T[]) => ReactNode;
  aside?: (key: string, rows: T[]) => ReactNode;
}

/** The status pills above the table. */
interface QuickFilter<T> {
  get: (row: T) => string;
  label?: (value: string) => string;
  tone?: (value: string) => FTone;
}

interface DataTableProps<T> {
  rows: readonly T[] | null | undefined;
  rowKey: (row: T) => string;
  columns: Column<T>[];
  /** Header row above the filter bar, as on a `Card`. */
  title?: string;
  sub?: ReactNode;
  /** Buttons at the right end of the header row. */
  aside?: ReactNode;
  /** Text searched by the search box; without it the search box is hidden. */
  text?: (row: T) => string;
  placeholder?: string;
  quick?: QuickFilter<T>;
  facets?: Facet<T>[];
  groupBy?: GroupLevel<T>[];
  onRow?: (row: T) => void;
  /** Buttons at the right end of the filter bar. */
  actions?: ReactNode;
  /** Extra controls before Filters (e.g. a tree multi-select). */
  tools?: ReactNode;
  noun?: string;
  pageSize?: 10 | 25 | 50;
  /** Compact rows until the user picks a density. */
  dense?: boolean;
  loading?: boolean;
  error?: unknown;
  /** Shown when there are no rows at all (not when filters hide them). */
  empty?: ReactNode;
  /** Remembers layout, density, columns and page size under this key. */
  storageKey?: string;
  /** Initial search text (e.g. from the URL). */
  initialQuery?: string;
  /** Called when the search text changes (to keep it in the URL). */
  onQueryChange?: (q: string) => void;
  /** Initial sort column id; `-id` sorts descending. */
  sort?: string;
}

const SEP = "\u0001";

/** Page bounds. Nested: whole innermost groups packed up to the page size; a bigger group gets its own pages. */
function pageBounds<T>(rows: T[], size: number, gkey: ((r: T) => string) | null): [number, number][] {
  const out: [number, number][] = [];
  if (!gkey) {
    for (let s = 0; s < rows.length; s += size) out.push([s, Math.min(rows.length, s + size)]);
  } else {
    const blocks: { k: string; s: number; e: number }[] = [];
    rows.forEach((r, i) => {
      const k = gkey(r);
      const last = blocks[blocks.length - 1];
      if (last && last.k === k) last.e = i + 1;
      else blocks.push({ k, s: i, e: i + 1 });
    });
    let cur: [number, number] | null = null;
    for (const b of blocks) {
      const n = b.e - b.s;
      if (n > size) {
        if (cur) out.push(cur);
        cur = null;
        for (let s = b.s; s < b.e; s += size) out.push([s, Math.min(b.e, s + size)]);
        continue;
      }
      if (cur && cur[1] - cur[0] + n > size) {
        out.push(cur);
        cur = null;
      }
      cur = cur ? [cur[0], b.e] : [b.s, b.e];
    }
    if (cur) out.push(cur);
  }
  if (!out.length) out.push([0, 0]);
  return out;
}

/** The redesign table. See the file comment for what it does. */
export function DataTable<T>(props: DataTableProps<T>) {
  const { rows: input, rowKey, columns, text, quick, facets = [], groupBy, onRow, noun = "items", storageKey } = props;
  const all = useMemo(() => (Array.isArray(input) ? (input as T[]) : []), [input]);
  const [q, setQ] = useState(props.initialQuery ?? "");
  const [qv, setQv] = useState("all");
  const [picked, setPicked] = useState<Set<string>[]>(() => facets.map(() => new Set()));
  const initSort = props.sort ? props.sort.replace(/^-/, "") : null;
  const [sort, setSort] = useState<string | null>(initSort);
  const [dir, setDir] = useState(props.sort?.startsWith("-") ? -1 : 1);
  const [page, setPage] = useState(0);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [view, setView] = useViewPrefs(storageKey, { dense: !!props.dense, grouped: !!groupBy, size: props.pageSize ?? (groupBy ? 25 : 10), hidden: columns.filter((c) => c.hidden).map((c) => c.id), order: columns.map((c) => c.id) });
  const searchRef = useRef<HTMLInputElement>(null);
  const nested = !!groupBy && view.grouped;

  // "/" focuses the search box unless the user is typing somewhere.
  useEffect(() => {
    if (!text) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.closest("input, textarea, select, [contenteditable=true]") || t.isContentEditable)) return;
      e.preventDefault();
      searchRef.current?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [text]);

  const needle = q.trim().toLowerCase();
  const sortCol = columns.find((c) => c.id === sort && c.sort);
  const gkey = groupBy ? (r: T) => groupBy.map((g) => String(g.get(r))).join(SEP) : null;

  // Computed every render, not memoised: the accessors (`text`, `quick.get`,
  // facet `get`, column `sort`) are inline lambdas that often read other
  // queries, so a memo keyed on the rows alone would search and sort stale values.
  const filtered = (() => {
    let out = all.filter((r) => {
      if (needle && text && !text(r).toLowerCase().includes(needle)) return false;
      if (quick && qv !== "all" && quick.get(r) !== qv) return false;
      return facets.every((f, i) => !picked[i]?.size || picked[i]!.has(String(f.get(r) ?? "")));
    });
    if (sortCol?.sort) {
      const sv = sortCol.sort;
      out = [...out].sort((a, b) => {
        const x = sv(a);
        const y = sv(b);
        return (x > y ? 1 : x < y ? -1 : 0) * dir;
      });
    }
    if (nested && gkey) {
      // Keep each group contiguous; the column sort applies inside a group.
      out = out
        .map((r, i) => [r, i] as const)
        .sort((a, b) => gkey(a[0]).localeCompare(gkey(b[0])) || a[1] - b[1])
        .map((x) => x[0]);
    }
    return out;
  })();

  const bounds = pageBounds(filtered, view.size, nested ? gkey : null);
  const pages = bounds.length;
  const cur = Math.min(page, pages - 1);
  const [from, to] = bounds[cur] ?? [0, 0];
  const slice = filtered.slice(from, to);

  const ordered = nested ? columns : view.order.map((id) => columns.find((c) => c.id === id)).filter((c): c is Column<T> => !!c).concat(columns.filter((c) => !view.order.includes(c.id)));
  const visible = ordered.filter((c) => !view.hidden.includes(c.id));

  // The selected pill stays even when no row has that value any more, so the
  // filter never gets stuck out of reach (it shows a count of 0).
  const quickVals = quick ? [...new Set([...all.map(quick.get), ...(qv !== "all" ? [qv] : [])])] : [];
  const quickLabel = (v: string) => (quick?.label ? quick.label(v) : v.replace(/_/g, " "));
  const facetCount = picked.reduce((a, s) => a + s.size, 0);
  const reset = () => {
    setQ("");
    props.onQueryChange?.("");
    setQv("all");
    setPicked(facets.map(() => new Set()));
    setPage(0);
  };
  const toggleFacet = (i: number, v: string) => {
    setPicked((p) => p.map((s, j) => (j === i ? (s.has(v) ? new Set([...s].filter((x) => x !== v)) : new Set([...s, v])) : s)));
    setPage(0);
  };
  const clickHead = (c: Column<T>) => {
    if (!c.sort) return;
    if (sort === c.id) setDir((d) => -d);
    else {
      setSort(c.id);
      setDir(1);
    }
  };
  const rowProps = (r: T) =>
    onRow
      ? {
          tabIndex: 0,
          className: "click",
          onClick: (e: React.MouseEvent) => {
            if ((e.target as HTMLElement).closest("button, a, input, select, label, [role=menuitem]")) return;
            onRow(r);
          },
          onKeyDown: (e: KeyboardEvent<HTMLTableRowElement>) => {
            if ((e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) {
              e.preventDefault();
              onRow(r);
            }
          },
        }
      : {};
  const leaf = (r: T, d: number) => (
    <tr key={rowKey(r)} {...rowProps(r)} className={`${onRow ? "click" : ""} ${d ? "in" : ""}`} style={{ ["--d" as string]: d }}>
      {visible.map((c) => (
        <td key={c.id} data-label={plainHeader(c)} className={c.right ? "r" : undefined}>
          {c.cell(r)}
        </td>
      ))}
    </tr>
  );

  // Body rows: group headers (collapsible) above their leaves.
  const body: ReactNode[] = [];
  if (nested && groupBy) {
    const contKey = from > 0 ? groupBy.map((g) => String(g.get(filtered[from - 1]!))) : null;
    let prev: string[] = [];
    for (const r of slice) {
      const keys = groupBy.map((g) => String(g.get(r)));
      const hiddenAt = (d: number) => keys.slice(0, d).some((_, j) => collapsed.has(keys.slice(0, j + 1).join(SEP)));
      keys.forEach((k, d) => {
        if (prev[d] === k && prev.slice(0, d).join(SEP) === keys.slice(0, d).join(SEP)) return;
        prev = keys.slice(0, d + 1);
        if (hiddenAt(d)) return;
        const path = keys.slice(0, d + 1).join(SEP);
        const members = filtered.filter((x) => groupBy.slice(0, d + 1).every((g, j) => String(g.get(x)) === keys[j]));
        const shut = collapsed.has(path);
        const cont = contKey && keys.slice(0, d + 1).every((x, j) => x === contKey[j]);
        const lvl = groupBy[d]!;
        body.push(
          <tr key={`g:${path}`} className={`gh d${d}`}>
            <td colSpan={visible.length}>
              <button
                type="button"
                className="ghb"
                style={{ ["--d" as string]: d }}
                aria-expanded={!shut}
                onClick={(e) => {
                  // A link in the header (a host, for example) opens its page only.
                  if (e.target instanceof Element && e.target.closest("a")) return;
                  setCollapsed((s) => (s.has(path) ? new Set([...s].filter((x) => x !== path)) : new Set([...s, path])));
                }}
              >
                {shut ? <ChevronRight className="i" /> : <ChevronDown className="i" />}
                {lvl.render(k, members)}
                <span className="gcount">{members.length}</span>
                {cont && <span className="gcont">continued</span>}
                {lvl.aside && <span className="gaside">{lvl.aside(k, members)}</span>}
              </button>
            </td>
          </tr>,
        );
      });
      if (!hiddenAt(groupBy.length)) body.push(leaf(r, groupBy.length));
    }
  } else for (const r of slice) body.push(leaf(r, 0));

  const nums: (number | "…")[] = [];
  for (let p = 0; p < pages; p++) {
    if (p === 0 || p === pages - 1 || Math.abs(p - cur) <= 1) nums.push(p);
    else if (nums[nums.length - 1] !== "…") nums.push("…");
  }

  const tokens: ReactNode[] = [];
  if (needle)
    tokens.push(
      <span key="q" className="tok">
        <span className="faint">Text</span> “{q.trim()}”
        <button type="button" aria-label="Remove" onClick={() => (setQ(""), props.onQueryChange?.(""))}>
          <X className="i" />
        </button>
      </span>,
    );
  if (quick && qv !== "all")
    tokens.push(
      <span key="quick" className="tok">
        <span className="faint">Status</span> {quickLabel(qv)}
        <button type="button" aria-label="Remove" onClick={() => (setQv("all"), setPage(0))}>
          <X className="i" />
        </button>
      </span>,
    );
  facets.forEach((f, i) =>
    picked[i]?.forEach((v) =>
      tokens.push(
        <span key={`${i}:${v}`} className="tok">
          <span className="faint">{f.label}</span> {v}
          <button type="button" aria-label="Remove" onClick={() => toggleFacet(i, v)}>
            <X className="i" />
          </button>
        </span>,
      ),
    ),
  );

  return (
    <section className="card dt">
      {props.title && (
        <div className="hd">
          <div className="grow" style={{ flexBasis: 200 }}>
            <h2>{props.title}</h2>
            {props.sub && <div className="xs muted">{props.sub}</div>}
          </div>
          {props.aside && <div className="r">{props.aside}</div>}
        </div>
      )}
      <div className="fbar">
        {text && (
          <label className="fsearch">
            <Search className="i" />
            <input
              ref={searchRef}
              placeholder={props.placeholder ?? "Search…"}
              aria-label="Search"
              value={q}
              data-bare
              onChange={(e) => {
                setQ(e.target.value);
                props.onQueryChange?.(e.target.value);
                setPage(0);
              }}
              onKeyDown={(e) => e.key === "Escape" && (setQ(""), props.onQueryChange?.(""))}
            />
            <span className="kbd">/</span>
          </label>
        )}
        {quick && (
          <div className="qwrap">
            <div className="qseg" role="group" aria-label="Status">
              {["all", ...quickVals].map((v) => (
                <button key={v} type="button" className={qv === v ? "on" : ""} onClick={() => (setQv(v), setPage(0))} aria-pressed={qv === v}>
                  {v === "all" ? (
                    "All"
                  ) : (
                    <>
                      <span className={`dot t-${(quick.tone ?? toneOf)(v) || "none"}`} />
                      {quickLabel(v)}
                    </>
                  )}
                  <span className="c">{v === "all" ? all.length : all.filter((r) => quick.get(r) === v).length}</span>
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="ftools">
          {props.tools}
          {facets.length > 0 && (
            <Pop
              width={280}
              trigger={
                <button type="button" className="fbtn" title="Filters">
                  <SlidersHorizontal className="i" />
                  <span>Filters</span>
                  {facetCount > 0 && <b className="fcount">{facetCount}</b>}
                </button>
              }
            >
              <div className="pop-h">
                <b>Filters</b>
                <span className="grow" />
                <button type="button" className="linkbtn" onClick={() => setPicked(facets.map(() => new Set()))}>
                  Reset
                </button>
              </div>
              <div className="pop-b" style={{ maxHeight: 420 }}>
                {facets.map((f, i) => {
                  const vals = [...new Set(all.map((r) => String(f.get(r) ?? "")))].filter(Boolean).sort();
                  return (
                    <div key={f.label} className="facet">
                      <div className="facet-h">{f.label}</div>
                      {vals.map((v) => (
                        <label key={v} className="cbx">
                          <input type="checkbox" checked={!!picked[i]?.has(v)} onChange={() => toggleFacet(i, v)} />
                          <span className="box">
                            <Check className="i" />
                          </span>
                          <span className="grow trunc">{v}</span>
                          <span className="faint xs">{all.filter((r) => String(f.get(r) ?? "") === v).length}</span>
                        </label>
                      ))}
                      {!vals.length && <div className="faint xs px-2">No values</div>}
                    </div>
                  );
                })}
              </div>
            </Pop>
          )}
          {groupBy && nested && (
            <button
              type="button"
              className="fbtn ico"
              title="Expand or collapse all groups"
              aria-label="Expand or collapse all groups"
              onClick={() => {
                if (collapsed.size) setCollapsed(new Set());
                else setCollapsed(new Set(filtered.map((r) => String(groupBy[0]!.get(r)))));
              }}
            >
              <Layers className="i" />
            </button>
          )}
          <ViewMenu columns={columns} view={view} setView={setView} grouped={!!groupBy} />
          {props.actions && <div className="factions">{props.actions}</div>}
        </div>
      </div>
      {tokens.length > 0 && (
        <div className="tokens">
          {tokens}
          <button type="button" className="linkbtn" onClick={reset}>
            Clear all
          </button>
          <span className="grow" />
          <span className="faint sm">{filtered.length} match</span>
        </div>
      )}
      {props.error ? (
        <div className="hint bad m-3">
          <Info className="i" />
          <div className="grow">{errorText(props.error)}</div>
        </div>
      ) : (
        <div className="tscroll">
          <table className={`t ${view.dense ? "dense" : ""}`}>
            <thead>
              <tr>
                {visible.map((c) => (
                  <th
                    key={c.id}
                    className={`${c.sort ? "sortable" : ""} ${sort === c.id ? "sorted" : ""} ${c.right ? "r" : ""}`}
                    style={c.width ? { width: c.width } : undefined}
                    aria-sort={sort === c.id ? (dir > 0 ? "ascending" : "descending") : undefined}
                  >
                    {c.sort ? (
                      <button type="button" className="sbtn" onClick={() => clickHead(c)}>
                        {c.header}
                        <span className="sarr" aria-hidden>
                          {sort === c.id ? (dir > 0 ? "↑" : "↓") : "↕"}
                        </span>
                      </button>
                    ) : (
                      c.header
                    )}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {props.loading && !all.length ? (
                Array.from({ length: 4 }, (_, i) => (
                  <tr key={`sk${i}`}>
                    <td colSpan={visible.length}>
                      <div className="h-5 animate-pulse rounded bg-panel-2" />
                    </td>
                  </tr>
                ))
              ) : slice.length ? (
                body
              ) : (
                <tr className="none">
                  <td colSpan={visible.length}>
                    {!all.length && props.empty ? (
                      props.empty
                    ) : (
                      <div className="empty">
                        <div className="tile">
                          <Filter className="i" />
                        </div>
                        <b>{all.length ? "Nothing matches" : `No ${noun} yet`}</b>
                        {all.length > 0 && (
                          <>
                            <div className="sm">Change the search or clear the filters.</div>
                            <button type="button" className="btn sm mt" onClick={reset}>
                              Clear filters
                            </button>
                          </>
                        )}
                      </div>
                    )}
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      )}
      <div className="pager">
        <span className="muted sm">
          <b>
            {filtered.length ? from + 1 : 0}–{to}
          </b>{" "}
          of {filtered.length} {noun}
          {filtered.length !== all.length && <span className="faint"> ({all.length} total)</span>}
        </span>
        <span className="grow" />
        <label className="psize sm muted" title={nested ? "Pages hold whole groups, up to this many rows" : undefined}>
          {nested ? "Up to" : "Rows"}
          <span className="seg">
            {[10, 25, 50].map((n) => (
              <button key={n} type="button" className={view.size === n ? "on" : ""} onClick={() => (setView({ size: n }), setPage(0))}>
                {n}
              </button>
            ))}
          </span>
        </label>
        <div className="pnums">
          <button type="button" className="pbtn" disabled={cur === 0} aria-label="Previous page" onClick={() => setPage(cur - 1)}>
            <ChevronLeft className="i" />
          </button>
          {nums.map((p, i) =>
            p === "…" ? (
              <span key={`e${i}`} className="faint">
                …
              </span>
            ) : (
              <button key={p} type="button" className={`pbtn ${p === cur ? "on" : ""}`} aria-current={p === cur ? "page" : undefined} onClick={() => setPage(p)}>
                {p + 1}
              </button>
            ),
          )}
          <button type="button" className="pbtn" disabled={cur >= pages - 1} aria-label="Next page" onClick={() => setPage(cur + 1)}>
            <ChevronRight className="i" />
          </button>
        </div>
      </div>
    </section>
  );
}
