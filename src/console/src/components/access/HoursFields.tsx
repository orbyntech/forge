// Start, end, time zone and days: the hours of an access window (D-335) and
// of a command rule (D-336).
import { DAYS } from "../../api/accessWindows";
import { browserZone, zoneGroups } from "../../lib/zones";
import { Input, Select } from "../ui";
import { DAY_LABEL, type HoursForm, endsNextDay } from "./windows";

export function HoursFields({ form, set }: { form: HoursForm; set: (p: Partial<HoursForm>) => void }) {
  const timed = !!form.start && !!form.end;
  const nextDay = timed && endsNextDay(form.start, form.end);
  const zone = browserZone();

  return (
    <>
      <div className="field">
        <div className="grid grid-cols-2 gap-2">
          <label className="block min-w-0 space-y-1">
            <span className="block text-xs font-semibold">Start</span>
            <Input type="time" value={form.start} onChange={(e) => set({ start: e.target.value })} />
          </label>
          <label className="block min-w-0 space-y-1">
            <span className="block text-xs font-semibold">
              End{nextDay && <span className="font-normal text-warn"> · next day</span>}
            </span>
            <Input type="time" value={form.end} onChange={(e) => set({ end: e.target.value })} />
          </label>
        </div>
        {timed && form.start === form.end && <span className="help">The same time twice is a whole day.</span>}
      </div>
      <div className="field">
        <label>Time zone</label>
        <Select aria-label="Time zone" value={form.zone} onChange={(e) => set({ zone: e.target.value })}>
          <option value="UTC">UTC</option>
          {zoneGroups(form.zone).map(([region, names]) => (
            <optgroup key={region} label={region}>
              {names.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </optgroup>
          ))}
        </Select>
        {zone && zone !== form.zone && (
          <button type="button" className="self-start text-xs text-accent hover:underline" onClick={() => set({ zone })}>
            Use mine ({zone})
          </button>
        )}
      </div>
      <div className="field">
        <label>Days</label>
        <div className="flex flex-wrap gap-1" role="group" aria-label="Days">
          {DAYS.map((d) => {
            const on = form.days.includes(d);
            return (
              <button
                key={d}
                type="button"
                aria-pressed={on}
                onClick={() => set({ days: on ? form.days.filter((x) => x !== d) : [...form.days, d] })}
                className={`h-7 min-w-10 rounded-md border px-2 text-xs transition focus-visible:outline-2 focus-visible:outline-accent ${on ? "border-accent bg-accent-soft font-medium text-accent" : "border-line bg-panel text-muted hover:text-fg"}`}
              >
                {DAY_LABEL[d]}
              </button>
            );
          })}
        </div>
        {nextDay && <span className="help">The night belongs to the day it opens on.</span>}
      </div>
    </>
  );
}
