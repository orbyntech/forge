import { Radio } from "lucide-react";
import { Fragment, type KeyboardEvent, type PointerEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";

import type { LiveEvent } from "../../api/types";
import { useEvents } from "../../app/events";
import { usePref } from "../../app/prefs";
import { NO_FILTERS, eventOptions, newestAt, viewEvents } from "../../lib/eventFeed";
import { dayLabel, eventLine } from "../../lib/eventText";
import { errorText } from "../../lib/errors";
import { JobDetail } from "../JobsDrawer";
import { Button, Drawer, Empty, Skeleton } from "../ui";
import { EventRow } from "./EventRow";
import { EventsBar } from "./EventsBar";

const MIN_H = 140;
/** Lines drawn at once; rows are full of links, and 500 of them take over a second to draw. */
const STEP = 100;
const clampH = (h: number) => Math.round(Math.min(window.innerHeight * 0.75, Math.max(MIN_H, h)));
const toHeight = (raw: string | null) => clampH(Number(raw) || 280);

/** The top edge: drag it, or use the arrow keys, to resize the panel. */
function Grip({ height, onHeight }: { height: number; onHeight: (h: number) => void }) {
  const drag = useRef<{ y: number; h: number } | null>(null);
  const move = (e: PointerEvent) => drag.current && onHeight(clampH(drag.current.h + drag.current.y - e.clientY));
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    onHeight(clampH(height + (e.key === "ArrowUp" ? 24 : -24)));
  };
  return (
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize events panel"
      aria-valuenow={height}
      aria-valuemin={MIN_H}
      aria-valuemax={Math.round(window.innerHeight * 0.75)}
      tabIndex={0}
      className="absolute -top-1 right-0 left-0 z-10 h-2 cursor-row-resize touch-none hover:bg-accent/30 focus-visible:bg-accent/40 focus-visible:outline-none"
      onKeyDown={onKey}
      onPointerDown={(e) => {
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { y: e.clientY, h: height };
      }}
      onPointerMove={move}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
    />
  );
}

/** The newest failure or warning since the panel opened, for screen readers. The list itself is silent: it changes every second. */
function Announcer({ events }: { events: LiveEvent[] }) {
  const [since] = useState(() => newestAt(events));
  const latest = events.filter((e) => e.at > since && (e.severity === "failure" || e.severity === "warning")).reduce<LiveEvent | null>((m, e) => (m && m.at >= e.at ? m : e), null);
  return (
    <p role="status" className="sr-only">
      {latest && eventLine(latest)}
    </p>
  );
}

/** Bottom panel with the live events: one line per job or change, newest last. */
export default function EventsDock() {
  const { events, loading, error, reload, cleared, restore, background, setBackground } = useEvents();
  const [height, setHeight] = usePref("forge.events.height", toHeight);
  const [filters, setFilters] = useState(NO_FILTERS);
  const [follow, setFollow] = useState(true);
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [drawn, setDrawn] = useState(STEP);
  const [job, setJob] = useState<string>();
  const list = useRef<HTMLDivElement>(null);
  const lastTop = useRef(0);

  const view = useMemo(() => viewEvents(events, { cleared, background, filters }), [events, cleared, background, filters]);
  const options = useMemo(() => eventOptions(viewEvents(events, { cleared, background, filters: NO_FILTERS }).shown), [events, cleared, background]);
  const rows = view.shown.slice(-drawn);
  const earlier = view.shown.length - rows.length;
  const newest = rows.at(-1)?.id;

  // Only a new line scrolls: a job that updates or a row that expands must not move what is being read.
  const toEnd = useCallback(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, []);
  useEffect(() => {
    if (follow) toEnd();
  }, [follow, newest, rows.length, height, toEnd]);

  // Scrolling up to read stops Follow; coming back to the end resumes it.
  const onScroll = () => {
    const el = list.current;
    if (!el) return;
    const atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    if (el.scrollTop < lastTop.current - 2 && !atEnd) setFollow(false);
    else if (atEnd && el.scrollTop > lastTop.current) setFollow(true);
    lastTop.current = el.scrollTop;
  };

  // The added lines go above, so the scroll position moves with them.
  const showEarlier = () => {
    const el = list.current;
    const before = el?.scrollHeight ?? 0;
    setFollow(false);
    flushSync(() => setDrawn(drawn + STEP));
    if (el) el.scrollTop += el.scrollHeight - before;
  };

  const toggle = useCallback((id: string) => {
    setExpanded((cur) => {
      const next = new Set(cur);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }, []);

  return (
    <section
      aria-label="Live events"
      // Above the phone's floating bottom navigation (30), below the menu (40) and dialogs (50).
      className="@container relative z-[31] flex max-h-[75vh] shrink-0 flex-col border-t border-line bg-panel shadow-[0_-4px_16px_rgba(0,0,0,0.12)]"
      style={{ height }}
    >
      <Grip height={height} onHeight={setHeight} />
      <EventsBar view={view} options={options} filters={filters} onFilters={setFilters} follow={follow} onFollow={() => setFollow(!follow)} />
      <Announcer events={view.shown} />
      {error !== null && (
        <p className="flex shrink-0 items-center gap-2 border-b border-line bg-warn-soft px-3 py-1 text-xs text-warn">
          <span className="min-w-0 truncate" title={errorText(error)}>
            Earlier events could not be loaded: {errorText(error)}
          </span>
          <button type="button" className="shrink-0 underline" onClick={reload}>
            Try again
          </button>
        </p>
      )}
      <div ref={list} onScroll={onScroll} role="log" aria-live="off" aria-label="Events, newest last" tabIndex={0} className="min-h-0 flex-1 overflow-y-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent">
        {view.shown.length > 0 ? (
          <ul className="pb-1">
            {earlier > 0 && (
              <li className="px-2.5 py-1">
                <button type="button" onClick={showEarlier} className="rounded text-xs text-accent hover:underline focus-visible:outline-2 focus-visible:outline-accent">
                  Show {Math.min(earlier, STEP)} earlier {earlier === 1 ? "event" : "events"}
                </button>
              </li>
            )}
            {rows.map((ev, i) => {
              const day = dayLabel(ev.start);
              const prev = rows[i - 1];
              return (
                <Fragment key={ev.id}>
                  {(prev ? dayLabel(prev.start) !== day : day !== "Today") && <li className="border-b border-line/60 px-2.5 pt-1.5 pb-0.5 text-2xs font-semibold text-faint">{day}</li>}
                  <EventRow ev={ev} expanded={expanded.has(ev.id)} onToggle={toggle} onOpenJob={setJob} />
                </Fragment>
              );
            })}
          </ul>
        ) : loading ? (
          <Skeleton rows={3} />
        ) : view.total > view.hidden ? (
          <Empty compact icon={<Radio />} title="No events match" action={<Button onClick={() => setFilters(NO_FILTERS)}>Clear filters</Button>}>
            Change the filters or the search.
          </Empty>
        ) : view.hidden > 0 ? (
          <Empty compact icon={<Radio />} title="Only background checks" action={<Button onClick={() => setBackground(true)}>Show them</Button>}>
            {view.hidden} routine {view.hidden === 1 ? "check" : "checks"} went well. One that fails is shown here.
          </Empty>
        ) : cleared > 0 && events.length > 0 ? (
          <Empty compact icon={<Radio />} title="Nothing new since you cleared the list" action={<Button onClick={restore}>Show earlier events</Button>}>
            New events appear here as they happen.
          </Empty>
        ) : (
          <Empty compact icon={<Radio />} title="No events yet">
            Deploys, health changes, alerts and node status appear here as they happen.
          </Empty>
        )}
      </div>
      <Drawer open={!!job} onOpenChange={(o) => !o && setJob(undefined)} title="Job" wide>
        {job && <JobDetail key={job} id={job} onNavigate={() => setJob(undefined)} onOpenJob={setJob} />}
      </Drawer>
    </section>
  );
}
