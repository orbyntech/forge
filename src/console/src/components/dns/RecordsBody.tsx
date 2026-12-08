import { Network, Pencil, Search, Trash2 } from "lucide-react";
import { useMemo } from "react";

import type { Rec } from "../../api/dns";
import { EDITABLE, TYPES, relName, ttlText } from "./model";
import { Badge, Empty, ErrorNote, IconButton, Input, Skeleton } from "../ui";

/** A zone's records: type chips with counts, a search and the table. */
export function RecordsBody({
  zone,
  records,
  error,
  q,
  onQ,
  typeFilter,
  onTypeFilter,
  onEdit,
  onDelete,
}: {
  zone: string;
  records: Rec[] | undefined;
  error: Error | null;
  q: string;
  onQ: (q: string) => void;
  typeFilter: string;
  onTypeFilter: (type: string) => void;
  onEdit: (rec: Rec) => void;
  onDelete: (rec: Rec) => void;
}) {
  const counts = useMemo(() => {
    const c: Record<string, number> = {};
    for (const r of records ?? []) c[r.type] = (c[r.type] ?? 0) + r.contents.length;
    return c;
  }, [records]);
  const rows = useMemo(() => {
    const needle = q.trim().toLowerCase();
    return (records ?? [])
      .filter((r) => typeFilter === "all" || r.type === typeFilter)
      .filter((r) => !needle || r.name.toLowerCase().includes(needle) || r.contents.some((c) => c.toLowerCase().includes(needle)))
      .sort((a, b) => Number(a.name !== zone) - Number(b.name !== zone) || a.name.localeCompare(b.name) || a.type.localeCompare(b.type));
  }, [records, typeFilter, q, zone]);

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 border-b border-line px-4 py-2.5">
        <div className="flex flex-wrap gap-1">
          {["all", ...Object.keys(counts).sort()].map((t) => (
            <button
              key={t}
              onClick={() => onTypeFilter(t)}
              className={`rounded-full border px-2.5 py-0.5 text-xs ${typeFilter === t ? "border-accent/40 bg-accent-soft text-accent" : "border-line text-muted hover:text-fg"}`}
            >
              {t === "all" ? "All" : t}
              <span className="ml-1 text-faint">{t === "all" ? Object.values(counts).reduce((a, b) => a + b, 0) : counts[t]}</span>
            </button>
          ))}
        </div>
        <div className="relative ml-auto w-full sm:w-56">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-faint" />
          <Input className="py-1 pl-8" value={q} onChange={(e) => onQ(e.target.value)} placeholder="Search name or value" />
        </div>
      </div>
      {zone && error ? (
        <ErrorNote error={error} />
      ) : !records ? (
        <Skeleton rows={5} />
      ) : rows.length === 0 ? (
        <Empty icon={<Network className="size-5" />} title={records.length ? "No matching records" : "No records"}>
          {!records.length && "Add an A record to point a name at a server."}
        </Empty>
      ) : (
        <div className="overflow-x-auto">
          <table className="w-full text-[13px]">
            <thead>
              <tr className="border-b border-line text-left text-[11px] tracking-wide text-faint uppercase">
                <th className="px-4 py-2 font-medium">Name</th>
                <th className="px-2 py-2 font-medium">Type</th>
                <th className="px-2 py-2 font-medium">Value</th>
                <th className="px-2 py-2 font-medium">TTL</th>
                <th />
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {rows.map((r) => {
                const locked = !EDITABLE.includes(r.type) || (r.type === "NS" && r.name === zone);
                return (
                  <tr key={`${r.name}/${r.type}`} className="group align-top hover:bg-panel-2/60">
                    <td className="px-4 py-2.5">
                      <span className="font-mono text-xs font-medium">{relName(r.name, zone)}</span>
                      {r.name !== zone && <div className="truncate font-mono text-[11px] text-faint">{r.name}</div>}
                    </td>
                    <td className="px-2 py-2.5">
                      <span className={`font-mono text-xs font-semibold ${TYPES[r.type]?.tone ?? "text-faint"}`}>{r.type}</span>
                    </td>
                    <td className="max-w-[420px] px-2 py-2.5">
                      <div className="flex flex-col gap-1">
                        {r.contents.map((c) => (
                          <span key={c} className="w-fit max-w-full truncate rounded bg-panel-2 px-1.5 py-0.5 font-mono text-xs" title={c}>
                            {c}
                          </span>
                        ))}
                      </div>
                    </td>
                    <td className="px-2 py-2.5 text-xs text-muted tabular-nums">{ttlText(r.ttl)}</td>
                    <td className="px-3 py-2 text-right whitespace-nowrap">
                      {locked ? (
                        <Badge>managed</Badge>
                      ) : (
                        <span className="opacity-60 group-hover:opacity-100">
                          <IconButton label="Edit" onClick={() => onEdit(r)}>
                            <Pencil className="size-4" />
                          </IconButton>
                          <IconButton label="Delete" className="hover:text-bad" onClick={() => onDelete(r)}>
                            <Trash2 className="size-4" />
                          </IconButton>
                        </span>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
