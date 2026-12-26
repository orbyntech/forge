import { Link } from "@tanstack/react-router";
import { Ban, ChevronRight, CircleCheck, CircleX, Clock, Loader2, TriangleAlert } from "lucide-react";
import { type MouseEvent, memo } from "react";

import type { LiveEvent } from "../../api/types";
import { CATEGORY_LABEL, type NamedRef, SEVERITY_LABEL, eventElapsed, eventLine, eventNote, eventState, isRunning, titleParts } from "../../lib/eventText";
import { Meta, MetaGrid } from "../feed/Feed";
import { useNow } from "../jobMeta";
import { duration, time } from "../ui";
import { CATEGORY_ICON } from "./eventIcons";

const linkCls = "rounded-sm hover:text-accent hover:underline focus-visible:text-accent focus-visible:underline focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-accent";

/** A name in an event, linked to its page. */
function RefLink({ of, className = linkCls }: { of: NamedRef; className?: string }) {
  const title = `Open ${of.kind} ${of.name}`;
  if (of.kind === "service") return <Link to="/services/$serviceId" params={{ serviceId: of.id }} className={className} title={title}>{of.name}</Link>;
  if (of.kind === "stack") return <Link to="/stacks/$stackId" params={{ stackId: of.id }} className={className} title={title}>{of.name}</Link>;
  if (of.kind === "node") return <Link to="/nodes/$nodeId" params={{ nodeId: of.id }} className={className} title={title}>{of.name}</Link>;
  return <Link to="/projects" search={{ sel: `env:${of.id}` }} className={className} title={title}>{of.name}</Link>;
}

/** A plain click opens the job over the current page; a modified one follows the link into a new tab. */
function JobLink({ ev, onOpenJob, className, children }: { ev: LiveEvent & { type: "job" }; onOpenJob: (id: string) => void; className: string; children: string }) {
  return (
    <Link
      to="/jobs"
      search={{ id: ev.job_id }}
      className={className}
      aria-label={`Open job: ${ev.title}`}
      onClick={(e) => {
        if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        onOpenJob(ev.job_id);
      }}
    >
      {children}
    </Link>
  );
}

/** The title and where it happened, on one line. */
function What({ ev, onOpenJob }: { ev: LiveEvent; onOpenJob: (id: string) => void }) {
  const { parts, rest } = titleParts(ev);
  const opener = parts.findIndex((p) => !p.ref && p.text.trim());
  return (
    <span className="col-start-3 block min-w-0 truncate" title={eventLine(ev)}>
      <span className="font-medium text-fg">
        {parts.map((p, i) => {
          if (p.ref) return <RefLink key={i} of={p.ref} />;
          if (ev.type !== "job" || i !== opener) return p.text;
          // The spaces around the words stay outside the link, so its underline ends with them.
          const words = p.text.trim();
          const [before = "", after = ""] = p.text.split(words);
          return (
            <span key={i}>
              {before}
              <JobLink ev={ev} onOpenJob={onOpenJob} className={linkCls}>
                {words}
              </JobLink>
              {after}
            </span>
          );
        })}
      </span>
      {rest.map((r) => (
        <span key={r.kind} className="text-muted">
          <span className="text-faint"> · </span>
          <RefLink of={r} />
        </span>
      ))}
    </span>
  );
}

/** Only a running row re-renders each second. */
function Ticking({ ev }: { ev: LiveEvent }) {
  const now = useNow(true);
  const ms = eventElapsed(ev, now);
  return ms === null ? null : (
    <>
      {" · "}
      <span className="font-mono text-2xs tabular-nums">{duration(Math.floor(ms / 1000) * 1000)}</span>
    </>
  );
}

function StateIcon({ ev }: { ev: LiveEvent }) {
  const cls = "mt-[3px] size-3.5 shrink-0";
  if (ev.type === "job" && ev.status === "running") return <Loader2 className={`${cls} animate-spin text-accent motion-reduce:animate-none`} aria-hidden />;
  if (ev.type === "job" && ev.status === "queued") return <Clock className={`${cls} text-faint`} aria-hidden />;
  if (ev.severity === "failure") return <CircleX className={`${cls} text-bad`} aria-label="Failure" />;
  if (ev.severity === "warning") return <TriangleAlert className={`${cls} text-warn`} aria-label="Warning" />;
  if (ev.type === "job" && ev.status === "cancelled") return <Ban className={`${cls} text-faint`} aria-hidden />;
  if (ev.severity === "ok") return <CircleCheck className={`${cls} text-ok`} aria-hidden />;
  return null;
}

/** State, reason and who. A failure wraps so its reason reads in full; anything else stays on one line. */
function Outcome({ ev }: { ev: LiveEvent }) {
  const failed = ev.severity === "failure";
  const note = eventNote(ev);
  // A failure or warning always says so in words, not only by its icon and colour.
  const state = eventState(ev) || (!note && (failed || ev.severity === "warning") ? SEVERITY_LABEL[ev.severity] : "");
  if (!state && !note && !ev.actor) return null;
  const tone = failed ? "text-bad" : ev.severity === "warning" ? "text-warn" : isRunning(ev) ? "text-accent" : "text-muted";
  return (
    <span className="col-start-3 row-start-2 flex min-w-0 items-start gap-1.5 @2xl:col-start-4 @2xl:row-start-1">
      <StateIcon ev={ev} />
      <span className={`min-w-0 ${failed ? "line-clamp-4 [overflow-wrap:anywhere]" : "truncate"} ${tone}`} title={failed ? undefined : [state, note].filter(Boolean).join(": ")}>
        {state && <span className={failed ? "font-medium" : ""}>{state}</span>}
        {isRunning(ev) && <Ticking ev={ev} />}
        {note && `${state ? (failed ? ": " : " · ") : ""}${note}`}
        {ev.actor && <span className="text-faint">{state || note ? ` · ${ev.actor}` : `by ${ev.actor}`}</span>}
      </span>
    </span>
  );
}

function Details({ ev, id, onOpenJob }: { ev: LiveEvent; id: string; onOpenJob: (id: string) => void }) {
  const job = ev.type === "job" ? ev : null;
  const took = eventElapsed(ev, ev.at);
  const state = eventState(ev);
  const note = eventNote(ev);
  const refs = (["service", "stack", "environment", "node"] as const).flatMap((kind) => (ev[kind] ? [{ ...ev[kind], kind }] : []));
  const names = { service: "Service", stack: "Stack", environment: "Environment", node: "Node" };
  return (
    <div id={id} className="border-t border-line/60 bg-panel-2/50 px-3 py-2 @2xl:pl-[6.75rem]">
      <MetaGrid>
        <Meta label="What" value={ev.title} wrap />
        <Meta label="Type" value={`${CATEGORY_LABEL[ev.category]} · ${SEVERITY_LABEL[ev.severity]}${ev.background ? " · background check" : ""}`} />
        {state && <Meta label="State" value={state} wrap />}
        {note && <Meta label={ev.severity === "failure" ? "Reason" : "Note"} value={note} copy={note} wrap />}
        {refs.map((r) => (
          <Meta key={r.kind} label={names[r.kind]}>
            <RefLink of={r} className="text-accent hover:underline" />
          </Meta>
        ))}
        <Meta label="By" value={ev.actor ?? "Forge"} />
        <Meta label={job ? "Started" : "Time"} value={time(job?.started_at ?? ev.start)} />
        {job && job.finished_at !== null && <Meta label="Finished" value={`${time(job.finished_at)}${took === null ? "" : ` (${duration(took)})`}`} />}
        {job ? <Meta label="Job ID" value={job.job_id} copy={job.job_id} mono /> : <Meta label="Event ID" value={ev.id} copy={ev.id} mono />}
      </MetaGrid>
      {job && (
        <div className="mt-1.5 text-xs">
          <JobLink ev={job} onOpenJob={onOpenJob} className="text-accent hover:underline">
            Open job
          </JobLink>
        </div>
      )}
    </div>
  );
}

/** One event: a line that updates in place, and its details when expanded. */
export const EventRow = memo(function EventRow({ ev, expanded, onToggle, onOpenJob }: { ev: LiveEvent; expanded: boolean; onToggle: (id: string) => void; onOpenJob: (id: string) => void }) {
  const { icon: Icon, cls } = CATEGORY_ICON[ev.category];
  const detailsId = `event-${ev.id}`;
  const edge = ev.severity === "failure" ? "border-l-bad bg-bad-soft" : ev.severity === "warning" ? "border-l-warn" : "border-l-transparent";

  // The whole line is a mouse target; the links and the arrow in it serve the keyboard.
  const onClick = (e: MouseEvent<HTMLElement>) => {
    if ((e.target as HTMLElement).closest("a, button") || window.getSelection()?.toString()) return;
    if (ev.type === "job") onOpenJob(ev.job_id);
    else onToggle(ev.id);
  };

  return (
    <li className={`border-l-2 ${edge}`}>
      <div
        onClick={onClick}
        className="grid cursor-pointer grid-cols-[auto_auto_minmax(0,1fr)_auto] items-start gap-x-2 gap-y-0 px-2 py-0.5 text-xs leading-5 hover:bg-panel-2 @2xl:grid-cols-[auto_auto_minmax(0,1fr)_minmax(0,1.1fr)_auto]"
      >
        <time dateTime={new Date(ev.start).toISOString()} title={`${time(ev.start)}${ev.at > ev.start ? `\nLast change ${time(ev.at)}` : ""}`} className="font-mono text-2xs leading-5 text-faint tabular-nums">
          {new Date(ev.start).toLocaleTimeString([], { hour12: false })}
        </time>
        <span className={`grid size-5 place-items-center rounded ${cls}`} title={CATEGORY_LABEL[ev.category]}>
          <Icon className="size-3.5" aria-label={CATEGORY_LABEL[ev.category]} />
        </span>
        <What ev={ev} onOpenJob={onOpenJob} />
        <Outcome ev={ev} />
        <button
          type="button"
          onClick={() => onToggle(ev.id)}
          aria-expanded={expanded}
          aria-controls={expanded ? detailsId : undefined}
          aria-label={`Details of ${ev.title}`}
          title={expanded ? "Hide details" : "Show details"}
          className="col-start-4 row-start-1 grid size-5 place-items-center rounded text-faint hover:bg-panel hover:text-fg focus-visible:outline-2 focus-visible:outline-accent @2xl:col-start-5"
        >
          <ChevronRight className={`size-3.5 transition ${expanded ? "rotate-90" : ""}`} />
        </button>
      </div>
      {expanded && <Details ev={ev} id={detailsId} onOpenJob={onOpenJob} />}
    </li>
  );
});
