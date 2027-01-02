// How an access window (D-335) is shown: a pill where a role is listed, and
// a row with its hours and the openings of the coming week.
import { Clock } from "lucide-react";

import type { Assignment } from "../../api/accessControl";
import type { AccessWindow, WindowStatus } from "../../api/accessWindows";
import { browserZone } from "../../lib/zones";
import { Pill } from "../ui/forge";
import { hoursText, openingText, standsNow, statusText, weekStrip } from "./windows";

type Windowed = Pick<Assignment, "window" | "window_status">;

/** `Open until 03:00`, or `null` without a window. */
export const windowState = ({ window: w, window_status: s }: Windowed, now = Date.now()): string | null => (!w ? null : s ? statusText(s, w.zone, now) : "Certain hours");

/** Name and hours, for a tooltip. */
export const windowTitle = (w: AccessWindow): string => `${w.name || "Access window"}: ${hoursText(w)}`;

export function WindowPill({ a, now = Date.now() }: { a: Windowed; now?: number }) {
  if (!a.window) return null;
  const open = !!a.window_status && standsNow(a.window_status, now).open;
  return (
    <Pill tone={open ? "ok" : "line"} title={windowTitle(a.window)} className="shrink-0">
      <Clock className="i" /> {windowState(a, now)}
    </Pill>
  );
}

/** One window of a role: where it stands, its hours and its week. */
export function WindowRow({ a, role, via, now = Date.now() }: { a: Windowed; role: string; via: string; now?: number }) {
  const w = a.window;
  if (!w) return null;
  const more = [
    w.finish_minutes > 0 ? `a running command may go on for ${w.finish_minutes} min` : "a running command ends with it",
    w.reason_required && "asks for a reason",
    w.skip_approval && "skips approvals",
  ].filter(Boolean);
  return (
    <li className="min-w-0 space-y-1 py-1.5">
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs">
        <b className="min-w-0 truncate" title={role}>
          {role}
        </b>
        <WindowPill a={a} now={now} />
        <span className="min-w-0 truncate text-muted" title={w.name}>
          {w.name || "Access window"}
        </span>
        {via && <span className="min-w-0 truncate text-2xs text-faint">{via}</span>}
      </div>
      <p className="text-2xs text-muted">
        {hoursText(w)} · {more.join(" · ")}
      </p>
      {a.window_status && <WeekStrip status={a.window_status} zone={w.zone} now={now} />}
    </li>
  );
}

/** The openings of the next seven days, with midnights by the clock of `zone`. */
function WeekStrip({ status, zone, now }: { status: WindowStatus; zone: string; now: number }) {
  const { bars, days } = weekStrip(status.openings, zone, now);
  const elsewhere = zone !== browserZone();
  const label = bars.length ? `Open in the next seven days: ${bars.map((b) => openingText(b.opening, zone)).join(", ")}` : "Not open in the next seven days";
  return (
    <div role="img" aria-label={label} className="max-w-lg pt-0.5">
      <div className="relative h-2.5 overflow-hidden rounded-sm border border-line bg-panel">
        {days.map((d) => (
          <span key={d.left} className="absolute inset-y-0 w-px bg-line" style={{ left: `${d.left}%` }} />
        ))}
        {bars.map((b) => (
          <span
            key={b.opening.from}
            className="absolute inset-y-0 min-w-[2px] bg-ok"
            style={{ left: `${b.left}%`, width: `${b.width}%` }}
            title={`${openingText(b.opening, zone)}${elsewhere ? ` in ${zone}; ${openingText(b.opening, browserZone())} your time` : ""}`}
          />
        ))}
      </div>
      <div className="relative h-4 text-2xs text-faint">
        {days.map((d) => (
          <span key={d.left} className="absolute pl-0.5" style={{ left: `${d.left}%` }}>
            {/* The last day has no room when it has only just begun. */}
            {d.left < 94 && d.label}
          </span>
        ))}
      </div>
      {!bars.length && <p className="text-2xs text-faint">Not open in the next seven days.</p>}
    </div>
  );
}
