import { useBlocker } from "@tanstack/react-router";
import { ChevronRight, LayoutGrid, List, ListTree, Loader2, type LucideIcon, Rows3 } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";

import { readPref, usePref, writePref } from "../../app/prefs";
import { Button } from "./buttons";
import { Confirm } from "./dialogs";

export type ViewMode = "list" | "cards" | "explorer";

/** One layout a page offers in its `ViewToggle`. */
export interface ViewOption<V extends string = string> {
  id: V;
  label: string;
  icon: LucideIcon;
}

export const VIEW_LIST: ViewOption<"list"> = { id: "list", label: "List", icon: List };
export const VIEW_CARDS: ViewOption<"cards"> = { id: "cards", label: "Cards", icon: LayoutGrid };
export const VIEW_EXPLORER: ViewOption<"explorer"> = { id: "explorer", label: "Explorer", icon: ListTree };
/** A grouped layout ("By cluster", "By environment"). */
export const groupedView = <V extends string>(id: V, label: string, icon: LucideIcon = Rows3): ViewOption<V> => ({ id, label, icon });

/** Remembered **List / Cards** choice for a catalog-style page (per browser). */
export function useViewPref(key: string, fallback: ViewMode = "list"): [ViewMode, (v: ViewMode) => void] {
  return usePref<ViewMode>(key, (v) => (v === "cards" || v === "list" || v === "explorer" ? v : fallback));
}

/**
 * A page's layout mode: `?view=` wins, else the remembered choice (per page,
 * per browser), else the first option. Choosing a mode remembers it and drops
 * `?view=` from the URL (the remembered choice then applies).
 */
export function usePageView<V extends string>(
  key: string,
  options: readonly ViewOption<V>[],
  url: string | undefined,
  setUrl: (v: V | undefined) => void,
): [V, (v: V) => void] {
  const valid = (v: string | null | undefined) => options.find((o) => o.id === v)?.id;
  const [pref, setPref] = useState<V | undefined>(() => valid(readPref(key)));
  const view = valid(url) ?? pref ?? options[0]?.id ?? ("list" as V);
  const setView = (v: V) => {
    setPref(v);
    writePref(key, v);
    setUrl(undefined);
  };
  return [view, setView];
}

const BUILTIN_VIEWS: Record<string, ViewOption> = { list: VIEW_LIST, cards: VIEW_CARDS, explorer: VIEW_EXPLORER };

/** Layout segmented control (List · Cards · By cluster …); pair it with `usePageView`. */
export function ViewToggle<V extends string>({ view, onChange, modes = ["list", "cards"] as unknown as readonly V[] }: { view: V; onChange: (v: V) => void; modes?: readonly (V | ViewOption<V>)[] }) {
  const opts = modes.map((m) => (typeof m === "string" ? ((BUILTIN_VIEWS[m] as ViewOption<V> | undefined) ?? { id: m, label: m, icon: List }) : m));
  return (
    <div className="inline-flex shrink-0 rounded-lg border border-line bg-panel p-0.5" role="group" aria-label="Layout">
      {opts.map(({ id, icon: Icon, label }) => (
        <button
          key={id}
          type="button"
          aria-pressed={view === id}
          onClick={() => onChange(id)}
          className={`press inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs whitespace-nowrap focus-visible:outline-2 focus-visible:outline-accent ${view === id ? "bg-accent-soft font-medium text-accent" : "text-muted hover:text-fg"}`}
        >
          <Icon className="size-3.5" aria-hidden /> {label}
        </button>
      ))}
    </div>
  );
}

/** One option of a `Segmented` control; `count` shows as a small number. */
export interface SegmentOption<S extends string> {
  id: S;
  label: ReactNode;
  count?: number;
  title?: string;
}

/** Compact segmented control (status tabs, Live / History). */
export function Segmented<S extends string>({ label, value, options, onChange }: { label: string; value: S; options: readonly SegmentOption<S>[]; onChange: (v: S) => void }) {
  return (
    <div role="tablist" aria-label={label} className="flex shrink-0 gap-0.5 overflow-x-auto overflow-y-hidden rounded-md bg-panel-2 p-0.5">
      {options.map((o) => (
        <button
          key={o.id}
          type="button"
          role="tab"
          aria-selected={value === o.id}
          title={o.title}
          onClick={() => onChange(o.id)}
          className={`press flex h-6 items-center gap-1.5 rounded px-2.5 text-xs whitespace-nowrap focus-visible:outline-2 focus-visible:outline-accent ${value === o.id ? "bg-panel font-medium text-fg shadow-sm" : "text-muted hover:text-fg"}`}
        >
          {o.label}
          {o.count !== undefined && <span className={`rounded px-1 font-mono text-[10px] tabular-nums ${value === o.id ? "bg-accent-soft text-accent" : "text-faint"}`}>{o.count}</span>}
        </button>
      ))}
    </div>
  );
}

/** One collapsible group of `GroupedSections`. */
export interface Section<T> {
  id: string;
  title: ReactNode;
  /** Right of the title: counts such as "3/4 online". */
  meta?: ReactNode;
  actions?: ReactNode;
  items: T[];
}

/**
 * Grouped layout: one collapsible section per group, each rendering the page's
 * own table rows through `children`. Empty groups are skipped.
 */
export function GroupedSections<T>({ sections, children, label = "Groups" }: { sections: Section<T>[]; children: (items: T[], section: Section<T>) => ReactNode; label?: string }) {
  const [closed, setClosed] = useState<Set<string>>(() => new Set());
  const flip = (id: string) =>
    setClosed((s) => {
      const n = new Set(s);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  return (
    <div className="divide-y divide-line" aria-label={label}>
      {sections
        .filter((s) => s.items.length > 0)
        .map((s) => {
          const open = !closed.has(s.id);
          return (
            <section key={s.id}>
              <div className="flex min-w-0 items-center gap-2 bg-panel-2/60 px-3 py-1.5">
                <button type="button" onClick={() => flip(s.id)} aria-expanded={open} className="press flex min-w-0 flex-1 items-center gap-1.5 rounded text-left text-sm-dense font-medium focus-visible:outline-2 focus-visible:outline-accent">
                  <ChevronRight className={`size-3.5 shrink-0 text-muted transition-transform duration-[var(--motion-fast)] ${open ? "rotate-90" : ""}`} aria-hidden />
                  <span className="min-w-0 truncate">{s.title}</span>
                  <span className="shrink-0 font-mono text-2xs font-normal text-faint tabular-nums">{s.meta ?? s.items.length}</span>
                </button>
                {s.actions}
              </div>
              {open && <div className="fade-in">{children(s.items, s)}</div>}
            </section>
          );
        })}
    </div>
  );
}

/**
 * Sticky bar at the bottom of the content area, shown only while a form has
 * unsaved changes (draft differs from the server value). Navigating away while
 * dirty asks first. Without `onSave`, Save submits the enclosing form (or the one named by `form`).
 */
export function UnsavedBar({
  dirty,
  onDiscard,
  onSave,
  form,
  saving,
  saveLabel = "Save",
  saveDisabled,
  summary,
  extra,
}: {
  dirty: boolean;
  onDiscard: () => void;
  onSave?: () => void;
  /** Id of the `<form>` Save submits when there is no `onSave` and the bar sits outside it. */
  form?: string;
  saving?: boolean;
  saveLabel?: string;
  /** Save is unavailable (e.g. invalid input); say why in `summary`. */
  saveDisabled?: boolean;
  /** Validation summary shown after "Unsaved changes". */
  summary?: ReactNode;
  /** Extra action left of Discard. */
  extra?: ReactNode;
}) {
  // Only leaving the page asks; tab and filter changes (search params) don't.
  const blocker = useBlocker({ shouldBlockFn: ({ current, next }) => dirty && current.pathname !== next.pathname, enableBeforeUnload: () => dirty, withResolver: true });
  return (
    <>
      {/* `-bottom-5` cancels `<main>`'s bottom padding so the bar sits on the bottom edge, as ActionBar does */}
      {dirty && (
        <div role="region" aria-label="Unsaved changes" className="bar-in sticky -bottom-5 z-20 mt-3 flex flex-wrap items-center justify-end gap-2 rounded-t-lg border border-b-0 border-line-strong bg-panel/95 px-3 py-1.5 shadow-[var(--shadow-pop)] backdrop-blur">
          <span className="mr-auto flex min-w-0 items-center gap-2 text-xs">
            <span className="size-1.5 shrink-0 rounded-full bg-warn" aria-hidden />
            <span className="font-medium">Unsaved changes</span>
            {summary && <span className="min-w-0 truncate text-bad">{summary}</span>}
          </span>
          {extra}
          <Button type="button" variant="ghost" onClick={onDiscard} disabled={saving}>
            Discard
          </Button>
          <Button type={onSave ? "button" : "submit"} form={form} variant="primary" onClick={onSave} disabled={saving || saveDisabled}>
            {saving && <Loader2 className="size-4 animate-spin" />}
            {saveLabel}
          </Button>
        </div>
      )}
      {blocker.status === "blocked" && (
        <Confirm
          open
          onOpenChange={(o) => !o && blocker.reset()}
          title="Leave without saving?"
          body="You have unsaved changes on this page. Leaving discards them."
          confirmLabel="Discard and leave"
          cancelLabel="Stay"
          onConfirm={() => blocker.proceed()}
        />
      )}
    </>
  );
}

/** A value that follows `value` after it stopped changing for `ms` (search boxes, live previews). */
export function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}
