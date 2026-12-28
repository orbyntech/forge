import { useMemo, useState } from "react";

import { type TimezoneView, useClearTimezone, useSetTimezone } from "../../api/server";
import { errorText, useToast } from "../../app/toast";
import { browserZone, zoneGroups } from "../../lib/zones";
import { SearchSelect } from "../SearchSelect";
import { Button, Field, Mono } from "../ui";

/** The time zone of the times in emails. Keyed on the stored value, so a save or reset resets it. */
export function TimezoneForm({ view }: { view: TimezoneView }) {
  const [name, setName] = useState(view.name);
  const save = useSetTimezone();
  const clear = useClearTimezone();
  const toast = useToast();
  const groups = useMemo(() => zoneGroups(view.name), [view.name]);
  const mine = browserZone();
  const done = {
    onSuccess: (v: TimezoneView) => toast(`Emails now show times in ${v.name}`),
    onError: (e: unknown) => toast(errorText(e), "error"),
  };
  const busy = save.isPending || clear.isPending;

  return (
    <form
      className="space-y-3 p-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (name === "UTC") clear.mutate(undefined, done);
        else save.mutate(name, done);
      }}
    >
      <Field
        label="Time zone of emails"
        hint="Emails show each time in this zone, followed by the same time in UTC. The console itself shows times in each person's own browser time."
      >
        <SearchSelect value={name} onChange={(e) => setName(e.target.value)} disabled={busy}>
          <option value="UTC">UTC (default)</option>
          {groups.map(([region, names]) => (
            <optgroup key={region} label={region}>
              {names.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </optgroup>
          ))}
        </SearchSelect>
      </Field>
      <p className="text-xs text-muted">
        A time in an email looks like this now: <Mono>{view.example}</Mono>
      </p>
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={busy || name === view.name}>
          Save
        </Button>
        {mine && mine !== name && (
          <Button type="button" variant="ghost" disabled={busy} onClick={() => setName(mine)}>
            Use mine ({mine})
          </Button>
        )}
      </div>
    </form>
  );
}
