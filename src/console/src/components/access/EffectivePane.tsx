// What a person can do at a resource, now or at another time, and which of
// their assignments give it then.
import { Loader2 } from "lucide-react";
import { useState } from "react";

import { type CatalogAction, type EffectiveSource, byArea, useEffectiveAccess } from "../../api/accessControl";
import { errorText } from "../../app/toast";
import { browserZone } from "../../lib/zones";
import { ago, time } from "../ui";
import { Pill } from "../ui/forge";
import { ScopeLabel, type ScopeIndex, scopePath } from "./scopes";
import { windowTitle } from "./WindowParts";

export function EffectivePane({ user, name, scope, idx, catalog }: { user: string; name: string; scope: string; idx: ScopeIndex; catalog: CatalogAction[] }) {
  // A `datetime-local` value; empty is now.
  const [when, setWhen] = useState("");
  const picked = when ? new Date(when).getTime() : NaN;
  const at = Number.isNaN(picked) ? undefined : picked;
  const q = useEffectiveAccess(user, scope, at);
  const zone = browserZone();

  return (
    <div className="space-y-2">
      <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-xs">
        <label className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <span>
            What can <b>{name}</b> do here at
          </span>
          <input
            type="datetime-local"
            value={when}
            onChange={(e) => setWhen(e.target.value)}
            className="h-7 rounded-md border border-line bg-panel px-2 text-xs"
            title={zone ? `In your time zone, ${zone}` : "In your time zone"}
          />
        </label>
        {at === undefined ? (
          <span className="text-faint">Now, until you choose a time.</span>
        ) : (
          <button type="button" className="text-accent hover:underline" onClick={() => setWhen("")}>
            Back to now
          </button>
        )}
        {q.isFetching && <Loader2 aria-label="Loading" className="size-3.5 animate-spin text-faint" />}
      </div>
      {q.isPending ? (
        <p className="text-xs text-faint">Loading effective access…</p>
      ) : q.isError ? (
        <p className="text-xs text-bad">{errorText(q.error)}</p>
      ) : (
        <>
          {at !== undefined && q.data.at === null && <p className="text-xs text-warn">This server is older and only knows about now. This is the present access.</p>}
          <Sources sources={q.data.sources} idx={idx} when={at === undefined || q.data.at === null ? "now" : "then"} />
          <ActionTags
            ids={q.data.actions.filter((a) => a.allowed).map((a) => a.action)}
            catalog={catalog}
            empty={at === undefined || q.data.at === null ? "No actions allowed here." : `No actions allowed here on ${time(at)}.`}
            note={at === undefined || q.data.at === null ? "Effective here, from every role, group and parent scope (applied changes only)." : `Effective here on ${time(at)}, as roles and groups are now.`}
          />
        </>
      )}
    </div>
  );
}

/** The assignments that reach the person here, and whether each grants at that time. */
function Sources({ sources, idx, when }: { sources: EffectiveSource[]; idx: ScopeIndex; when: "now" | "then" }) {
  if (!sources.some((s) => s.window)) return null;
  return (
    <ul className="space-y-0.5 text-xs" aria-label="Assignments">
      {sources.map((s, i) => (
        <li key={s.assignment_id || i} className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
          <Pill tone={s.open ? "ok" : "line"} className="shrink-0" title={s.window ? windowTitle(s.window) : "Grants at every hour"}>
            {s.open ? `grants ${when}` : `closed ${when}`}
          </Pill>
          <span className="min-w-0 truncate font-medium">{s.profile_name || "—"}</span>
          <span className="min-w-0 truncate text-muted">
            {s.window ? `in the window ${s.window.name || "without a name"}` : "at every hour"}
            {s.via === "group" && ` via group ${s.group_name ?? "—"}`}
          </span>
          <span className="min-w-0 text-faint" title={scopePath(idx, s.scope)}>
            <ScopeLabel idx={idx} scope={s.scope} />
          </span>
          {s.expires_at && (
            <span className="text-2xs text-warn" title={time(s.expires_at)}>
              expires {ago(s.expires_at)}
            </span>
          )}
        </li>
      ))}
    </ul>
  );
}

/** Actions grouped by area as small tags, with label and description in the tooltip. */
export function ActionTags({ ids, catalog, note, empty = "No actions allowed here." }: { ids: string[]; catalog: CatalogAction[]; note?: string; empty?: string }) {
  const set = new Set(ids);
  const known = catalog.filter((a) => set.has(a.action));
  const unknown = ids.filter((i) => !catalog.some((a) => a.action === i));
  if (ids.length === 0) return <span className="text-xs text-muted">{empty}</span>;
  return (
    <div className="space-y-1">
      {note && <p className="text-2xs text-faint">{note}</p>}
      {byArea(known).map(({ area, actions }) => (
        <div key={area} className="flex min-w-0 flex-wrap items-center gap-1">
          <span className="w-28 shrink-0 truncate text-2xs text-muted" title={area}>
            {area}
          </span>
          {actions.map((a) => (
            <span key={a.action} className="inline-flex h-5 items-center gap-1 rounded-full border border-grant-line bg-grant-soft px-2 font-mono text-[10px] text-grant" title={[a.label, a.description, a.mfa ? "Needs MFA" : ""].filter(Boolean).join("\n")}>
              {a.action}
              {a.mfa && <span className="font-sans font-semibold text-grant-narrow">MFA</span>}
            </span>
          ))}
        </div>
      ))}
      {unknown.length > 0 && <p className="font-mono text-[10px] text-faint">{unknown.join(" ")}</p>}
    </div>
  );
}
