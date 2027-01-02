import * as Popover from "@radix-ui/react-popover";
import { Check, ChevronDown, ChevronRight, Minus, Search, X } from "lucide-react";
import { type KeyboardEvent, useId, useMemo, useRef, useState } from "react";
import { shortId } from "../lib/shortId";

/** A child row (e.g. a node a service runs on). */
export interface TreeLeaf {
  id: string;
  label: string;
  /** Small muted chip after the label (e.g. "standby"). */
  badge?: string;
}

/** One ancestor level above a group (e.g. its project, then its environment). */
export interface TreeSection {
  id: string;
  label: string;
  /** Tooltip of the header; defaults to `label`. */
  title?: string;
}

/** A selectable row (e.g. a service). Children are shown only when there are two or more. */
export interface TreeGroup {
  id: string;
  label: string;
  /**
   * Ancestors shown as headers above the group, outermost first (project,
   * environment). Headers select or clear every group under them; the
   * selection itself still holds group ids only. Pass groups sorted by path
   * so each header appears once.
   */
  path?: TreeSection[];
  /** Fuller name for the trigger and tooltips (e.g. `shop/prod/api`); defaults to `label`. */
  title?: string;
  /** Muted count after the label; defaults to the number of children. */
  count?: number;
  children: TreeLeaf[];
}

/**
 * What is selected: whole groups, plus single leaves of groups that are not
 * whole. A group never appears in both.
 */
export interface TreeSelection {
  groups: string[];
  leaves: { group: string; leaf: string }[];
}

export const emptyTreeSelection: TreeSelection = { groups: [], leaves: [] };

type State = "on" | "off" | "mixed";

/** Pure selection rules, exported for reuse and tests. */
export const treeRules = {
  groupState(sel: TreeSelection, g: TreeGroup): State {
    if (sel.groups.includes(g.id)) return "on";
    return sel.leaves.some((l) => l.group === g.id) ? "mixed" : "off";
  },
  /** Off → whole group; mixed → whole group; on → nothing of it. */
  toggleGroup(sel: TreeSelection, g: TreeGroup): TreeSelection {
    const leaves = sel.leaves.filter((l) => l.group !== g.id);
    const groups = sel.groups.filter((x) => x !== g.id);
    return treeRules.groupState(sel, g) === "on" ? { groups, leaves } : { groups: [...groups, g.id], leaves };
  },
  /** Unchecking a leaf of a whole group leaves its siblings; checking every leaf collapses to the group. */
  toggleLeaf(sel: TreeSelection, g: TreeGroup, leaf: string): TreeSelection {
    const others = sel.leaves.filter((l) => l.group !== g.id);
    const groups = sel.groups.filter((x) => x !== g.id);
    let mine: string[];
    if (sel.groups.includes(g.id)) mine = g.children.map((c) => c.id).filter((c) => c !== leaf);
    else {
      const cur = new Set(sel.leaves.filter((l) => l.group === g.id).map((l) => l.leaf));
      if (cur.has(leaf)) cur.delete(leaf);
      else cur.add(leaf);
      mine = [...cur];
    }
    if (g.children.length > 0 && g.children.every((c) => mine.includes(c.id))) return { groups: [...groups, g.id], leaves: others };
    return { groups, leaves: [...others, ...mine.map((m) => ({ group: g.id, leaf: m }))] };
  },
  count: (sel: TreeSelection) => sel.groups.length + sel.leaves.length,
  /**
   * A row's count with its unit ("1 service", "2 nodes"). Headers count the
   * groups under them and groups count their leaves, so the unit keeps an
   * environment's "1 service" from reading against its service's "2 nodes".
   */
  countLabel: (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`,
};

type Row =
  | { kind: "section"; key: string; label: string; title: string; depth: number; groups: TreeGroup[] }
  | { kind: "group"; g: TreeGroup; key: string; depth: number }
  | { kind: "leaf"; g: TreeGroup; leaf: TreeLeaf; key: string; depth: number };

const pathOf = (g: TreeGroup): TreeSection[] => (Array.isArray(g.path) ? g.path : []);
const titleOf = (g: TreeGroup) => g.title ?? g.label;
/** Key of the header at `depth` above `g` (its path ids up to that level). */
const sectionKey = (g: TreeGroup, depth: number) => `s:${pathOf(g).slice(0, depth + 1).map((x) => x.id).join("/")}`;

/** Header state from the groups under it: all whole → on, any part → mixed. */
function sectionState(sel: TreeSelection, groups: TreeGroup[]): State {
  if (groups.length && groups.every((g) => sel.groups.includes(g.id))) return "on";
  return groups.some((g) => treeRules.groupState(sel, g) !== "off") ? "mixed" : "off";
}

/** On → clear every group under the header; otherwise select them all whole. */
function toggleSection(sel: TreeSelection, groups: TreeGroup[]): TreeSelection {
  const ids = new Set(groups.map((g) => g.id));
  const rest = { groups: sel.groups.filter((x) => !ids.has(x)), leaves: sel.leaves.filter((l) => !ids.has(l.group)) };
  return sectionState(sel, groups) === "on" ? rest : { groups: [...rest.groups, ...ids], leaves: rest.leaves };
}

/** Left padding per tree level, in px. */
const STEP = 12;
/** Left padding of the top level, in px. A row's checkbox starts 22px after its padding (arrow and gap). */
const PAD = 4;

/**
 * Multi-select over a two-level tree (groups → leaves), e.g. service → node,
 * optionally under header levels (project → environment) that select every
 * group beneath them.
 * Search filters groups and leaves (a matching leaf keeps its group visible
 * and expanded). Keyboard: ↓ from the search box enters the tree; ↑/↓ move,
 * Home/End jump, →/← expand/collapse (← on a leaf goes to its group),
 * Space/Enter toggle, typing returns to the search box, Esc closes.
 */
export function TreeMultiSelect({
  groups,
  value,
  onChange,
  placeholder = "All",
  label,
  noun = "items",
  itemNoun,
  leafNoun = "node",
  className = "",
  searchPlaceholder = "Search services and nodes…",
}: {
  groups: TreeGroup[];
  /** Placeholder of the search box in the popover. */
  searchPlaceholder?: string;
  value: TreeSelection;
  onChange: (next: TreeSelection) => void;
  /** Trigger text when nothing is selected. */
  placeholder?: string;
  /** Accessible name of the trigger and tree. */
  label: string;
  /** Plural used in the footer ("3 services"). */
  noun?: string;
  /** Singular of `noun`, for header counts ("1 service"); defaults to `noun` without its final "s". */
  itemNoun?: string;
  /** Singular name of a leaf, for group counts ("2 nodes"). */
  leafNoun?: string;
  className?: string;
}) {
  const one = itemNoun ?? noun.replace(/s$/, "");
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const n = treeRules.count(value);

  // Labels for the trigger; ids no longer in `groups` (stale links) fall back to a short id.
  const byId = useMemo(() => new Map(groups.map((g) => [g.id, g])), [groups]);
  const names = [
    ...value.groups.map((id) => {
      const g = byId.get(id);
      return g ? titleOf(g) : shortId(id);
    }),
    ...value.leaves.map((l) => {
      const g = byId.get(l.group);
      return `${g ? titleOf(g) : shortId(l.group)} · ${g?.children.find((c) => c.id === l.leaf)?.label ?? shortId(l.leaf)}`;
    }),
  ];
  const summary = n === 0 ? placeholder : n === 1 ? names[0]! : `${names[0]} +${n - 1}`;

  return (
    <div className={`relative ${className.includes("w-") ? "" : "w-full"} ${className}`}>
      <Popover.Root open={open} onOpenChange={setOpen}>
        <Popover.Trigger asChild>
          <button
            ref={btn}
            type="button"
            aria-haspopup="tree"
            aria-label={`${label}: ${summary}`}
            title={n > 1 ? names.join("\n") : summary}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                setOpen(true);
              }
            }}
            className={`flex h-8 w-full items-center gap-2 rounded-md border bg-panel pr-1.5 pl-2.5 text-left text-sm-dense transition-[border-color,box-shadow] hover:border-faint/60 focus-visible:border-accent focus-visible:shadow-[0_0_0_3px_color-mix(in_srgb,var(--color-accent)_18%,transparent)] focus-visible:outline-none aria-expanded:border-accent ${n ? "border-accent/60" : "border-line"} ${n ? "pr-7" : ""}`}
          >
            <span className={`min-w-0 flex-1 truncate ${n ? "" : "text-faint"}`}>{summary}</span>
            {n > 1 && <span className="shrink-0 rounded bg-accent-soft px-1 font-mono text-[10.5px] text-accent tabular-nums">{n}</span>}
            {!n && <ChevronDown className={`size-3.5 shrink-0 text-faint transition ${open ? "rotate-180" : ""}`} />}
          </button>
        </Popover.Trigger>
        {n > 0 && (
          <button
            type="button"
            aria-label={`Clear ${label.toLowerCase()} filter`}
            title="Clear"
            onClick={() => {
              onChange(emptyTreeSelection);
              btn.current?.focus();
            }}
            className="absolute top-1/2 right-1.5 grid size-5 -translate-y-1/2 place-items-center rounded text-faint hover:bg-panel-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
          >
            <X className="size-3.5" />
          </button>
        )}
        <Popover.Portal>
          <Popover.Content
            align="start"
            sideOffset={4}
            collisionPadding={8}
            onOpenAutoFocus={(e) => e.preventDefault()}
            onCloseAutoFocus={(e) => {
              e.preventDefault();
              btn.current?.focus();
            }}
            style={{ width: "max(var(--radix-popover-trigger-width), 260px)" }}
            className="z-[100] overflow-hidden rounded-md border border-line bg-panel text-sm-dense shadow-[0_8px_28px_rgba(0,0,0,0.18)]"
          >
            <Panel groups={groups} value={value} onChange={onChange} label={label} noun={noun} one={one} leafNoun={leafNoun} searchPlaceholder={searchPlaceholder} />
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}

/** The popover body; mounts on open, so search and expansion reset each time. */
function Panel({
  groups,
  value,
  onChange,
  label,
  noun,
  one,
  leafNoun,
  searchPlaceholder,
}: {
  groups: TreeGroup[];
  value: TreeSelection;
  onChange: (s: TreeSelection) => void;
  label: string;
  noun: string;
  /** Singular of `noun`. */
  one: string;
  leafNoun: string;
  searchPlaceholder: string;
}) {
  const uid = useId();
  const [q, setQ] = useState("");
  // Start with partially selected groups expanded, so the chosen nodes are visible.
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(value.leaves.map((l) => l.group)));
  // Headers start open; this holds the ones the user folded.
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [active, setActive] = useState(-1);
  const input = useRef<HTMLInputElement>(null);
  const tree = useRef<HTMLDivElement>(null);

  const needle = q.trim().toLowerCase();
  const rows: Row[] = useMemo(() => {
    // Which groups match: the search covers every level (`shop/prod/api`, a node name).
    const visible: { g: TreeGroup; kids: TreeLeaf[]; hit: boolean }[] = [];
    for (const g of groups) {
      const nested = g.children.length >= 2;
      const full = [...pathOf(g).map((x) => x.label), g.label].join("/").toLowerCase();
      const gHit = !needle || full.includes(needle);
      const kids = nested ? g.children.filter((c) => gHit || c.label.toLowerCase().includes(needle)) : [];
      if (!gHit && !kids.length) continue;
      visible.push({ g, kids, hit: gHit });
    }

    // Groups under each header, so a header selects exactly what it shows.
    const under = new Map<string, TreeGroup[]>();
    for (const { g } of visible) for (let d = 0; d < pathOf(g).length; d++) under.set(sectionKey(g, d), [...(under.get(sectionKey(g, d)) ?? []), g]);

    const out: Row[] = [];
    const emitted = new Set<string>();
    for (const { g, kids, hit } of visible) {
      const path = pathOf(g);
      let hidden = false;
      for (let d = 0; d < path.length && !hidden; d++) {
        const key = sectionKey(g, d);
        if (!emitted.has(key)) {
          emitted.add(key);
          out.push({ kind: "section", key, label: path[d]!.label, title: path[d]!.title ?? path[d]!.label, depth: d, groups: under.get(key) ?? [] });
        }
        if (!needle && collapsed.has(key)) hidden = true;
      }
      if (hidden) continue;
      out.push({ kind: "group", g, key: `g:${g.id}`, depth: path.length });
      const show = needle && !hit ? true : expanded.has(g.id);
      if (show) for (const c of kids) out.push({ kind: "leaf", g, leaf: c, key: `l:${g.id}:${c.id}`, depth: path.length + 1 });
    }
    return out;
  }, [groups, needle, expanded, collapsed]);
  const cur = active >= 0 && active < rows.length ? active : -1;
  const rowId = (i: number) => `${uid}-r${i}`;

  const isOpen = (g: TreeGroup) => g.children.length >= 2 && (expanded.has(g.id) || rows.some((r) => r.kind === "leaf" && r.g.id === g.id));
  const setExp = (g: TreeGroup, on: boolean) =>
    setExpanded((s) => {
      const next = new Set(s);
      if (on) next.add(g.id);
      else next.delete(g.id);
      return next;
    });

  const sectionOpen = (key: string) => !!needle || !collapsed.has(key);
  const setSection = (key: string, on: boolean) =>
    setCollapsed((s) => {
      const next = new Set(s);
      if (on) next.delete(key);
      else next.add(key);
      return next;
    });
  /** The nearest row above `i` that is one level up (its header or group). */
  const parentOf = (i: number) => {
    const d = rows[i]?.depth ?? 0;
    for (let j = i - 1; j >= 0; j--) if ((rows[j]?.depth ?? 0) < d) return j;
    return -1;
  };

  const focusRow = (i: number) => {
    setActive(i);
    tree.current?.focus();
    tree.current?.querySelector(`#${CSS.escape(rowId(i))}`)?.scrollIntoView({ block: "nearest" });
  };
  const toggle = (r: Row) =>
    onChange(r.kind === "section" ? toggleSection(value, r.groups) : r.kind === "group" ? treeRules.toggleGroup(value, r.g) : treeRules.toggleLeaf(value, r.g, r.leaf.id));

  const onTreeKey = (e: KeyboardEvent) => {
    const r = rows[cur];
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        if (rows.length) focusRow(Math.min(rows.length - 1, cur + 1));
        return;
      case "ArrowUp":
        e.preventDefault();
        if (cur <= 0) { setActive(-1); input.current?.focus(); }
        else focusRow(cur - 1);
        return;
      case "Home":
        e.preventDefault();
        if (rows.length) focusRow(0);
        return;
      case "End":
        e.preventDefault();
        if (rows.length) focusRow(rows.length - 1);
        return;
      case "ArrowRight":
        e.preventDefault();
        if (r?.kind === "section") {
          if (!sectionOpen(r.key)) setSection(r.key, true);
          else if ((rows[cur + 1]?.depth ?? 0) > r.depth) focusRow(cur + 1);
        } else if (r?.kind === "group" && r.g.children.length >= 2) {
          if (!isOpen(r.g)) setExp(r.g, true);
          else if (rows[cur + 1]?.kind === "leaf") focusRow(cur + 1);
        }
        return;
      case "ArrowLeft": {
        e.preventDefault();
        if (r?.kind === "group" && isOpen(r.g) && !needle) setExp(r.g, false);
        else if (r?.kind === "section" && sectionOpen(r.key) && !needle) setSection(r.key, false);
        else if (r) {
          const up = parentOf(cur);
          if (up >= 0) focusRow(up);
        }
        return;
      }
      case " ":
      case "Enter":
        e.preventDefault();
        if (r) toggle(r);
        return;
    }
    // Type-to-search: printable keys go to the search box (focus moves before the key lands).
    if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) input.current?.focus();
  };

  const selected = treeRules.count(value);
  return (
    <>
      <div className="flex items-center gap-1.5 border-b border-line px-2.5">
        <Search className="size-3.5 shrink-0 text-faint" />
        <input
          ref={input}
          autoFocus
          data-bare
          value={q}
          onChange={(e) => (setQ(e.target.value), setActive(-1))}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" && rows.length) { e.preventDefault(); focusRow(0); }
            else if (e.key === "Enter" && rows.length) { e.preventDefault(); focusRow(0); }
          }}
          placeholder={searchPlaceholder}
          aria-label={`Search ${label.toLowerCase()}`}
          aria-controls={`${uid}-tree`}
          className="h-8 w-full min-w-0 bg-transparent text-sm-dense outline-none placeholder:text-faint"
        />
      </div>
      <div
        ref={tree}
        id={`${uid}-tree`}
        role="tree"
        aria-label={label}
        aria-multiselectable
        tabIndex={rows.length ? 0 : -1}
        aria-activedescendant={cur >= 0 ? rowId(cur) : undefined}
        onKeyDown={onTreeKey}
        onFocus={() => cur < 0 && rows.length && setActive(0)}
        className="group/tree max-h-72 overflow-y-auto py-1 outline-none"
      >
        {rows.map((r, i) => {
          const isActive = i === cur;
          if (r.kind === "section") {
            const sState = sectionState(value, r.groups);
            const sOpen = sectionOpen(r.key);
            return (
              <div
                key={r.key}
                id={rowId(i)}
                role="treeitem"
                aria-level={r.depth + 1}
                aria-checked={sState === "mixed" ? "mixed" : sState === "on"}
                aria-selected={sState === "on"}
                aria-expanded={sOpen}
                onMouseDown={(e) => e.preventDefault()}
                onMouseMove={() => !isActive && setActive(i)}
                onClick={() => (setActive(i), toggle(r))}
                style={{ paddingLeft: PAD + r.depth * STEP }}
                className={`relative flex cursor-pointer items-center gap-1.5 py-1 pr-2.5 ${isActive ? "bg-accent-soft text-fg" : ""} ${isActive ? "group-focus-visible/tree:shadow-[inset_2px_0_0_var(--color-accent)]" : ""}`}
              >
                <button
                  type="button"
                  tabIndex={-1}
                  aria-hidden
                  onClick={(e) => (e.stopPropagation(), setActive(i), setSection(r.key, !sOpen))}
                  className="-mr-1 grid size-5 shrink-0 place-items-center rounded text-faint hover:bg-panel-2 hover:text-fg"
                >
                  {sOpen ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                </button>
                <Box state={sState} />
                <span className={`min-w-0 flex-1 truncate text-xs ${r.depth === 0 ? "font-medium text-muted" : "text-muted"} ${sState !== "off" ? "text-fg" : ""}`} title={r.title}>
                  {r.label}
                </span>
                <span className="shrink-0 font-mono text-2xs text-faint tabular-nums">{treeRules.countLabel(r.groups.length, one, noun)}</span>
              </div>
            );
          }
          const state: State =
            r.kind === "group" ? treeRules.groupState(value, r.g) : value.groups.includes(r.g.id) || value.leaves.some((l) => l.group === r.g.id && l.leaf === r.leaf.id) ? "on" : "off";
          const indent = (r.depth - (r.kind === "leaf" ? 1 : 0)) * STEP;
          const nested = r.kind === "group" && r.g.children.length >= 2;
          const opened = nested && isOpen(r.g);
          const count = r.kind === "group" ? (r.g.count ?? r.g.children.length) : 0;
          // The tree line stops at the last node of its service.
          const nextRow = rows[i + 1];
          const lastLeaf = r.kind === "leaf" && !(nextRow?.kind === "leaf" && nextRow.g.id === r.g.id);
          return (
            <div
              key={r.key}
              id={rowId(i)}
              role="treeitem"
              aria-level={r.depth + 1}
              aria-checked={state === "mixed" ? "mixed" : state === "on"}
              aria-selected={state === "on"}
              aria-expanded={nested ? opened : undefined}
              onMouseDown={(e) => e.preventDefault()}
              onMouseMove={() => !isActive && setActive(i)}
              onClick={() => (setActive(i), toggle(r))}
              style={{ paddingLeft: (r.kind === "leaf" ? 46 : PAD) + indent }}
              className={`relative flex cursor-pointer items-center gap-1.5 py-1 pr-2.5 ${isActive ? "bg-accent-soft text-fg" : ""} ${isActive ? "group-focus-visible/tree:shadow-[inset_2px_0_0_var(--color-accent)]" : ""}`}
            >
              {r.kind === "leaf" && (
                // Elbow connector (|_) from the service's checkbox to this node's.
                <span aria-hidden className="pointer-events-none absolute inset-y-0 w-3" style={{ left: 32 + indent }}>
                  <span className={`absolute left-0 top-0 w-px bg-line ${lastLeaf ? "h-1/2" : "h-full"}`} />
                  <span className="absolute left-0 top-1/2 h-px w-full bg-line" />
                </span>
              )}
              {r.kind === "group" &&
                (nested ? (
                  <button
                    type="button"
                    tabIndex={-1}
                    aria-hidden
                    onClick={(e) => (e.stopPropagation(), setActive(i), setExp(r.g, !opened))}
                    className="-mr-1 grid size-5 shrink-0 place-items-center rounded text-faint hover:bg-panel-2 hover:text-fg"
                  >
                    {opened ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
                  </button>
                ) : (
                  <span aria-hidden className="-mr-1 size-5 shrink-0" />
                ))}
              <Box state={state} />
              <span className={`min-w-0 flex-1 truncate ${r.kind === "leaf" ? "text-muted" : ""} ${state !== "off" ? "text-fg" : ""}`} title={r.kind === "group" ? titleOf(r.g) : r.leaf.label}>
                {r.kind === "group" ? r.g.label : r.leaf.label}
              </span>
              {r.kind === "leaf" && r.leaf.badge && <span className="shrink-0 rounded bg-panel-2 px-1 text-[10.5px] text-faint">{r.leaf.badge}</span>}
              {r.kind === "group" && (
                <span className="shrink-0 font-mono text-2xs text-faint tabular-nums">{treeRules.countLabel(count, leafNoun)}</span>
              )}
            </div>
          );
        })}
        {!rows.length && <div className="px-2.5 py-2 text-faint">{groups.length ? "No matches" : `No ${noun}`}</div>}
      </div>
      <div className="flex items-center gap-3 border-t border-line px-2.5 py-1.5 text-xs">
        <button
          type="button"
          className="text-accent hover:underline disabled:cursor-not-allowed disabled:text-faint disabled:no-underline"
          disabled={!groups.length || (value.groups.length === groups.length && !value.leaves.length)}
          onClick={() => onChange({ groups: groups.map((g) => g.id), leaves: [] })}
        >
          Select all
        </button>
        <button type="button" className="text-accent hover:underline disabled:cursor-not-allowed disabled:text-faint disabled:no-underline" disabled={!selected} onClick={() => onChange(emptyTreeSelection)}>
          Clear
        </button>
        <span className="ml-auto font-mono text-2xs text-faint tabular-nums">{selected ? `${selected} selected` : `all ${noun}`}</span>
      </div>
    </>
  );
}

function Box({ state }: { state: State }) {
  return (
    <span
      aria-hidden
      className={`grid size-3.5 shrink-0 place-items-center rounded-[3px] border transition-colors ${state === "off" ? "border-line-strong bg-panel" : "border-accent bg-accent text-white"}`}
    >
      {state === "on" && <Check className="size-3" strokeWidth={3} />}
      {state === "mixed" && <Minus className="size-3" strokeWidth={3} />}
    </span>
  );
}
