import { Globe, RefreshCw, Search } from "lucide-react";

import type { Zone } from "../../api/dns";
import { ErrorNote, IconButton, Input, Panel, Skeleton } from "../ui";

/** The zones on the DNS node, with a filter; the chosen one is highlighted. */
export function ZoneList({
  zones,
  error,
  zone,
  filter,
  onFilter,
  onPick,
  onRefresh,
  onAdd,
}: {
  zones: Zone[] | undefined;
  error: Error | null;
  zone: string;
  filter: string;
  onFilter: (filter: string) => void;
  onPick: (zone: string) => void;
  onRefresh: () => void;
  onAdd: () => void;
}) {
  const shownZones = (zones ?? []).filter((z) => z.name.includes(filter.toLowerCase()));
  return (
    <Panel
      title={`Zones${zones ? ` (${zones.length})` : ""}`}
      actions={
        <IconButton label="Refresh zones" onClick={onRefresh}>
          <RefreshCw className="size-4" />
        </IconButton>
      }
    >
      <div className="border-b border-line p-2">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" />
          <Input className="py-1 pl-8" value={filter} onChange={(e) => onFilter(e.target.value)} placeholder="Filter zones" />
        </div>
      </div>
      {error ? (
        <ErrorNote error={error} />
      ) : !zones ? (
        <Skeleton rows={3} />
      ) : (
        <ul className="max-h-[60vh] overflow-y-auto p-1.5">
          {shownZones.map((z) => (
            <li key={z.name}>
              <button
                className={`flex w-full items-center gap-2.5 rounded-md px-2.5 py-2 text-left ${zone === z.name ? "bg-accent-soft text-accent" : "hover:bg-panel-2"}`}
                onClick={() => onPick(z.name)}
              >
                <Globe className="size-4 shrink-0 opacity-70" />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-sm-dense font-medium">{z.name.replace(/\.$/, "")}</span>
                  <span className="block text-2xs text-faint">serial {z.serial}</span>
                </span>
              </button>
            </li>
          ))}
          {shownZones.length === 0 && (
            <li className="px-3 py-6 text-center text-sm-dense text-muted">
              {zones.length === 0 ? (
                <>
                  No zones yet.{" "}
                  <button className="text-accent hover:underline" onClick={onAdd}>
                    Create one
                  </button>
                </>
              ) : (
                "No match."
              )}
            </li>
          )}
        </ul>
      )}
    </Panel>
  );
}
