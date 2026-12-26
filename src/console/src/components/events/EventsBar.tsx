import { ArrowDownToLine, ChevronDown, Radio, SlidersHorizontal, Trash2 } from "lucide-react";
import { useState } from "react";

import { useEvents } from "../../app/events";
import { type EventFilters, type EventView, NO_FILTERS, activeFilters, eventOptions } from "../../lib/eventFeed";
import { FilterBar } from "../filters/FilterBar";
import { IconButton, Switch } from "../ui";

/** The panel's one bar: count, filters, the background switch, Follow, Clear and Close. A narrow panel folds the filters behind a button. */
export function EventsBar({
  view,
  options,
  filters,
  onFilters,
  follow,
  onFollow,
}: {
  view: EventView;
  options: ReturnType<typeof eventOptions>;
  filters: EventFilters;
  onFilters: (f: EventFilters) => void;
  follow: boolean;
  onFollow: () => void;
}) {
  const events = useEvents();
  const [unfolded, setUnfolded] = useState(false);
  const set = activeFilters(filters);
  const def = (id: "environment" | "node" | "category" | "severity", label: string) => ({
    id,
    label,
    options: options[id],
    value: filters[id],
    onChange: (v: string[]) => onFilters({ ...filters, [id]: v }),
    multi: true,
    disabled: options[id].length === 0 && filters[id].length === 0,
    title: options[id].length === 0 ? `No event names ${id === "environment" ? "an" : "a"} ${label.toLowerCase()} yet` : undefined,
  });

  return (
    <div className="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-b border-line bg-panel-2/60 px-2 py-1">
      <h2 className="flex items-center gap-1.5 text-xs font-semibold text-fg">
        <Radio className="size-3.5 text-accent" aria-hidden /> Live events
      </h2>
      <span
        className="font-mono text-2xs whitespace-nowrap text-faint tabular-nums"
        title={view.hidden ? `${view.hidden} background ${view.hidden === 1 ? "check" : "checks"} hidden` : undefined}
      >
        {view.shown.length} of {view.total}
      </span>
      {events.offline && <span className="text-2xs text-warn">Reconnecting…</span>}
      <button
        type="button"
        aria-expanded={unfolded}
        onClick={() => setUnfolded(!unfolded)}
        className={`press inline-flex h-7 items-center gap-1 rounded-full border px-2.5 text-xs focus-visible:outline-2 focus-visible:outline-accent @4xl:hidden ${set ? "border-accent/50 bg-accent-soft text-accent" : "border-line bg-panel text-muted"}`}
      >
        <SlidersHorizontal className="size-3.5" aria-hidden /> Filters{set > 0 && ` · ${set}`}
      </button>
      <div className={`${unfolded ? "block" : "hidden"} order-last min-w-0 basis-full @4xl:order-none @4xl:block @4xl:flex-1 @4xl:basis-0 [&_.w-56]:w-40 [&>div]:mb-0 [&>div]:gap-1.5`}>
        <FilterBar
          search={{ value: filters.q, onChange: (q) => onFilters({ ...filters, q }), placeholder: "Search events" }}
          filters={[def("environment", "Environment"), def("node", "Node"), def("category", "Type"), def("severity", "Severity")]}
          onClear={() => onFilters(NO_FILTERS)}
        >
          <span className="text-xs whitespace-nowrap text-muted [&_button]:text-xs">
            <Switch checked={events.background} onChange={events.setBackground} label="Show background checks" title="Routine checks Forge runs on its own. One that failed is always shown." />
          </span>
        </FilterBar>
      </div>
      <div className="ml-auto flex items-center gap-0.5">
        <button
          type="button"
          aria-pressed={follow}
          onClick={onFollow}
          title="Keep the newest event in view"
          className={`press inline-flex h-7 items-center gap-1 rounded-md px-2 text-xs focus-visible:outline-2 focus-visible:outline-accent ${follow ? "bg-accent-soft text-accent" : "text-muted hover:bg-panel hover:text-fg"}`}
        >
          <ArrowDownToLine className="size-3.5" aria-hidden /> Follow
        </button>
        <IconButton label="Clear: hide everything up to now" className="size-7!" disabled={view.total === 0} onClick={events.clear}>
          <Trash2 className="size-4" />
        </IconButton>
        <IconButton label="Close events" className="size-7!" onClick={() => events.setOpen(false)}>
          <ChevronDown className="size-4" />
        </IconButton>
      </div>
    </div>
  );
}
