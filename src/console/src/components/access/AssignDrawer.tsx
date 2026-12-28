// Assigns a role at a resource with more choices than the "+ Add" list: an
// expiry and an access window (D-335). It stages the change like the list
// does; nothing is written until Apply.
import { useState } from "react";

import { type CatalogAction, type Profile, useEffectiveAccess } from "../../api/accessControl";
import { DAYS } from "../../api/accessWindows";
import { useMe } from "../../api/hooks";
import { useToast } from "../../app/toast";
import { useForm } from "../../lib/useForm";
import { browserZone, zoneGroups } from "../../lib/zones";
import { Foot } from "../team/UserDrawers";
import { Drawer, Input, Select, Switch } from "../ui";
import { Hint } from "../ui/forge";
import { EXPIRY_OPTIONS } from "./AddPopover";
import type { BuiltinHeld } from "./builtin";
import { type AccessModel, type Principal, type Staging, assignKey, standingAccess, unassignKey, windowAssignKey } from "./model";
import { type ScopeIndex, type ScopeNode, scopePath } from "./scopes";
import { DAY_LABEL, type WindowForm, emptyWindowForm, endsNextDay, hoursText, overlapOf, overlapText, windowBody, windowProblem } from "./windows";

interface Props {
  principal: Principal;
  name: string;
  node: ScopeNode;
  idx: ScopeIndex;
  model: AccessModel;
  staging: Staging;
  roles: Profile[];
  catalog: CatalogAction[];
  /** The built-in roles the person has here. */
  builtins: BuiltinHeld[];
  onClose: () => void;
}

export function AssignDrawer({ principal, name, node, idx, model, staging, roles, catalog, builtins, onClose }: Props) {
  const [form, set] = useForm({ role: "", expiry: "", replace: true });
  const [win, setWin] = useForm<WindowForm>(() => ({ ...emptyWindowForm(), on: true }));
  const [now] = useState(() => Date.now());
  const toast = useToast();

  const role = roles.find((r) => r.id === form.role);
  const held = model.heldAt(principal, node.key);
  // The same role without hours, at this very place: what a window would replace.
  const present = held.filter((h) => h.direct && !h.assignment.window && h.assignment.profile_id === form.role);
  const replaced = win.on && form.replace ? present : [];
  const leaving = new Set([...replaced.map((h) => h.assignment.id), ...held.filter((h) => staging.has(unassignKey(h.assignment.id))).map((h) => h.assignment.id)]);
  const overlap = win.on && role ? overlapOf(role.actions, standingAccess(held, builtins, model, catalog, leaving)) : null;

  const again = !win.on && present.some((h) => !leaving.has(h.assignment.id));
  const problem = !role ? "Choose a role" : again ? `${name} has this role here already` : windowProblem(win, now);

  const submit = () => {
    const wrong = problem ?? windowProblem(win, Date.now());
    if (wrong || !role) {
      toast(wrong ?? "Choose a role", "error");
      return;
    }
    const window = windowBody(win);
    const key = window ? windowAssignKey(principal, role.id, node.key, window.name) : assignKey(principal, role.id, node.key);
    staging.stage({
      type: "assign",
      key,
      ...(principal.kind === "user" ? { user_id: principal.id } : { group_id: principal.id }),
      profile_id: role.id,
      scope: node.key,
      ...(form.expiry ? { expires_in_minutes: Number(form.expiry) } : {}),
      ...(window ? { window } : {}),
    });
    // The new assignment first, so that there is no moment without access.
    for (const h of replaced) staging.stage({ type: "unassign", key: unassignKey(h.assignment.id), assignment: h.assignment, after: key });
    onClose();
  };

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && onClose()}
      title="Assign a role"
      sub={`To ${name} at ${scopePath(idx, { kind: node.kind, id: node.id })}`}
      footer={<Foot form="assign-role" busy={false} label="Stage assignment" onCancel={onClose} disabled={!!problem} note={problem ?? "Not applied yet"} />}
    >
      <form
        id="assign-role"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <div className="field">
          <label>Role</label>
          <Select aria-label="Role" value={form.role} onChange={(e) => set({ role: e.target.value })}>
            <option value="">{roles.length ? "Choose a role…" : "No roles yet"}</option>
            {roles.map((r) => (
              <option key={r.id} value={r.id} data-code={`${r.actions.length} action${r.actions.length === 1 ? "" : "s"}`}>
                {r.name}
              </option>
            ))}
          </Select>
        </div>
        <div className="field">
          <label>Expires</label>
          <Select aria-label="Expires" value={form.expiry} onChange={(e) => set({ expiry: e.target.value })}>
            {EXPIRY_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
        </div>
        <div className="field">
          <Switch checked={win.on} onChange={(on) => setWin({ on })} label="Only at certain hours" />
          <span className="help">{win.on ? "Outside of these hours the assignment grants nothing: no terminal, no deploy, no API call." : "It grants at every hour."}</span>
        </div>
        {win.on && <WindowFields form={win} set={setWin} scope={node.key} />}
        {win.on && present.length > 0 && (
          <div className="field">
            <Switch checked={form.replace} onChange={(replace) => set({ replace })} label={`Remove ${role?.name ?? "the role"} without hours`} />
            <span className="help">{name} has this role here at every hour now. It is removed after the new assignment is made.</span>
          </div>
        )}
        {role && overlap && <Hint tone="warn">{overlapText(name, role.name, overlap)} Take that access away for the hours to count.</Hint>}
      </form>
    </Drawer>
  );
}

function WindowFields({ form, set, scope }: { form: WindowForm; set: (p: Partial<WindowForm>) => void; scope: string }) {
  const me = useMe().data?.user?.id ?? "";
  // Setting approvals aside takes the right to change the rules that ask for them.
  const mine = useEffectiveAccess(me, scope).data;
  const maySkip = !mine || mine.actions.some((a) => a.action === "remote.rules" && a.allowed);
  const timed = !!form.start && !!form.end;
  const nextDay = timed && endsNextDay(form.start, form.end);
  const zone = browserZone();

  return (
    <>
      <div className="field">
        <label htmlFor="aw-name">Name</label>
        <Input id="aw-name" value={form.name} onChange={(e) => set({ name: e.target.value })} placeholder="Night maintenance" maxLength={80} />
        <span className="help">A refusal names it, so say what the window is for.</span>
      </div>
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
      <div className="field">
        <div className="grid grid-cols-2 gap-2">
          <label className="block min-w-0 space-y-1">
            <span className="block text-xs font-semibold">First day (optional)</span>
            <Input type="date" value={form.firstDay} onChange={(e) => set({ firstDay: e.target.value })} />
          </label>
          <label className="block min-w-0 space-y-1">
            <span className="block text-xs font-semibold">Last day (optional)</span>
            <Input type="date" value={form.lastDay} min={form.firstDay || undefined} onChange={(e) => set({ lastDay: e.target.value })} />
          </label>
        </div>
      </div>
      <div className="field">
        <label htmlFor="aw-finish">Minutes to finish</label>
        <Input id="aw-finish" type="number" inputMode="numeric" min={0} max={240} className="w-24" value={form.finish} onChange={(e) => set({ finish: e.target.value })} />
        <span className="help">How long a single command that runs when the window closes may go on. A shell closes at once, after a warning 10 minutes and 1 minute before.</span>
      </div>
      <div className="field">
        <Switch checked={form.reason} onChange={(reason) => set({ reason })} label="Ask for a reason" />
        <span className="help">For every shell and command in the window.</span>
        <Switch
          checked={form.skipApproval}
          onChange={(skipApproval) => set({ skipApproval })}
          disabled={!maySkip && !form.skipApproval}
          title={maySkip ? undefined : "Needs the right to manage command rules here (remote.rules)"}
          label="Skip approvals"
        />
        <span className={form.skipApproval ? "xs t-warn" : "help"}>
          {maySkip ? "Command rules that ask for an approval do not hold in the window: nobody else looks at a command first." : "Needs the right to manage command rules here."}
        </span>
      </div>
      {timed && form.days.length > 0 && <p className="mb-3 text-xs text-muted">Open {hoursText(form)}.</p>}
    </>
  );
}
