import { Loader2, RefreshCw } from "lucide-react";

import { type DataStoreView, useRefreshDataStore } from "../../api/datastore";
import { ago, bytes, IconButton } from "../ui";
import { colorOf, inOrder, LABEL } from "./areas";
import { CompactButton } from "./CompactButton";

/** The size of the database as one bar: every kind of data, then the free room. */
export function StorageBar({ view, refreshing }: { view: DataStoreView; refreshing: boolean }) {
  const refresh = useRefreshDataStore();
  const sqlite = view.engine === "sqlite";
  const free = view.free_bytes ?? 0;
  const parts = [
    ...inOrder(view).map((a) => ({ key: a.area as string, name: LABEL[a.area], size: a.bytes, fill: colorOf(a.area) })),
    ...(free > 0 ? [{ key: "free", name: "Free room", size: free, fill: "var(--ds-free)" }] : []),
  ].filter((p) => p.size > 0);
  const total = parts.reduce((n, p) => n + p.size, 0);
  const facts = [
    `${sqlite ? "SQLite" : "PostgreSQL"} ${view.version}`,
    view.wal_bytes === null ? null : `${bytes(view.wal_bytes)} write-ahead log`,
    sqlite ? null : "reuses the room of deleted data by itself",
    `read ${ago(view.read_at)}`,
  ].filter(Boolean);
  return (
    <section className="card p-5" aria-label="Size of the database">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <div className="text-4xl font-semibold tracking-tight">{bytes(view.size_bytes)}</div>
          <div className="mt-1 text-muted">{facts.join(" · ")}</div>
        </div>
        <div className="flex items-center gap-2">
          {sqlite && <CompactButton view={view} />}
          <IconButton label="Read the figures again" onClick={refresh} disabled={refreshing}>
            {refreshing ? <Loader2 className="size-4 animate-spin" /> : <RefreshCw className="size-4" />}
          </IconButton>
        </div>
      </div>
      <div className="mt-4 flex h-7 gap-0.5" role="img" aria-label={parts.map((p) => `${p.name} ${bytes(p.size)}`).join(", ")}>
        {parts.map((p) => (
          <div
            key={p.key}
            title={`${p.name}: ${bytes(p.size)}, ${Math.round((p.size / total) * 100)}%`}
            className={`min-w-[3px] basis-0 rounded-[4px] ${p.key === "free" ? "ring-1 ring-line-strong ring-inset" : ""}`}
            style={{ flexGrow: p.size, background: p.fill }}
          />
        ))}
      </div>
      <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-1.5 text-xs">
        {parts.map((p) => (
          <li key={p.key} className="flex items-center gap-1.5">
            <span aria-hidden className={`size-2.5 rounded-[3px] ${p.key === "free" ? "ring-1 ring-line-strong ring-inset" : ""}`} style={{ background: p.fill }} />
            {p.name}
            <span className="text-muted tabular-nums">{bytes(p.size)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
