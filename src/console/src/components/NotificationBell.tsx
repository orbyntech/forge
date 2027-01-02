import { Link } from "@tanstack/react-router";
import { ArrowRight, Bell, CircleArrowUp } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../api/access";
import { useAlarms } from "../api/alerts";
import { useServers } from "../api/hooks";
import { useUpdateRows } from "../api/packageUpdates";
import { nodeName, type UpdateRow } from "../api/types";
import { readJsonPref, writeJsonPref } from "../app/prefs";
import { markSeen, newUpdates, pendingUpdates, toSeen, updateText } from "../lib/packageUpdates";
import { Pop } from "./ui/forge";
import { UpdateKindBadge } from "./updates/PackageUpdateBadge";
import { shortId } from "../lib/shortId";

const SEEN_KEY = "forge.updates.seen";
const SHOWN = 6;

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/**
 * The header bell: firing alerts, and package updates this browser has not
 * shown yet. Opening it marks those as seen, so each version tells once.
 */
export function NotificationBell() {
  const caps = useMyCapabilities().data;
  const alarms = useAlarms(true, caps?.alerts_view === true).data;
  const rows = useUpdateRows();
  const nodes = useServers(caps?.software_updates === true).data ?? [];
  const [seen, setSeen] = useState(() => toSeen(readJsonPref<unknown>(SEEN_KEY, {})));
  /** The updates that were new when the popover opened; null while it is closed. */
  const [shown, setShown] = useState<UpdateRow[] | null>(null);
  if (!caps?.alerts_view && !caps?.software_updates) return null;

  const firing = (Array.isArray(alarms) ? alarms : []).filter((a) => a.state === "firing").length;
  const fresh = newUpdates(rows, seen);
  const pending = pendingUpdates(rows).length;
  const title = [firing && plural(firing, "firing alert"), fresh.length && plural(fresh.length, "new package update")].filter(Boolean).join(", ") || "Notifications";
  const host = (id: string) => {
    const n = nodes.find((x) => x.id === id);
    return n ? nodeName(n) : shortId(id);
  };

  const onOpenChange = (open: boolean) => {
    setShown(open ? fresh : null);
    if (!open || !fresh.length) return;
    // Another tab may have marked others since.
    const next = markSeen(rows, toSeen(readJsonPref<unknown>(SEEN_KEY, {})));
    setSeen(next);
    writeJsonPref(SEEN_KEY, next);
  };
  const close = () => setShown(null);

  return (
    <Pop
      align="end"
      width={340}
      open={shown !== null}
      onOpenChange={onOpenChange}
      trigger={
        <button type="button" className="iconbtn" title={title} aria-label={title}>
          <Bell className="i" />
          {(firing > 0 || fresh.length > 0) && <span className="pip" style={firing ? undefined : { background: "var(--color-accent)" }} />}
        </button>
      }
    >
      <div className="pop-b text-sm-dense">
        {caps.alerts_view && (
          <Link to="/alerts" onClick={close} className="flex items-center gap-2 rounded-md px-2 py-2 hover:bg-panel-2">
            <Bell className={`size-4 shrink-0 ${firing ? "text-bad" : "text-faint"}`} aria-hidden />
            <span className="min-w-0 flex-1">{firing ? plural(firing, "alert") + " firing" : "No alerts firing"}</span>
            <ArrowRight className="size-3.5 shrink-0 text-faint" aria-hidden />
          </Link>
        )}
        {caps.software_updates && (
          <>
            {shown?.slice(0, SHOWN).map((r) => (
              <Link key={r.installation_id} to="/apps-updates" search={{ q: r.name, node: r.server_id }} onClick={close} className="flex items-start gap-2 rounded-md px-2 py-1.5 hover:bg-panel-2">
                <CircleArrowUp className="mt-0.5 size-4 shrink-0 text-accent" aria-hidden />
                <span className="min-w-0 flex-1">
                  <span className="block truncate" title={`${r.name} on ${host(r.server_id)}`}>
                    <b className="font-medium">{r.name}</b> <span className="text-muted">on {host(r.server_id)}</span>
                  </span>
                  <span className="block truncate font-mono text-2xs text-muted tabular-nums" title={`${r.installed} → ${r.candidate}`}>
                    {updateText(r)}
                  </span>
                </span>
                <UpdateKindBadge r={r} />
              </Link>
            ))}
            <Link to="/apps-updates" onClick={close} className="flex items-center gap-2 rounded-md px-2 py-2 text-muted hover:bg-panel-2">
              <CircleArrowUp className="size-4 shrink-0 text-faint" aria-hidden />
              <span className="min-w-0 flex-1">
                {!pending ? "No package updates" : shown?.length ? `All ${plural(pending, "package update")}` : `No new updates · ${pending} available`}
              </span>
              <ArrowRight className="size-3.5 shrink-0 text-faint" aria-hidden />
            </Link>
          </>
        )}
      </div>
    </Pop>
  );
}
