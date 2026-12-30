import { ChevronRight, Lock } from "lucide-react";
import { useState } from "react";

import type { DataStoreView, StoreAreaView } from "../../api/datastore";
import { bytes } from "../ui";
import { colorOf, inOrder, isClearable, LABEL } from "./areas";
import { CleanUp } from "./CleanUp";
import { StorageBar } from "./StorageBar";

const KEPT: Partial<Record<StoreAreaView["area"], string>> = {
  audit_log: "The signed record of every change",
  configuration: "Accounts, nodes, services, sites, secrets and settings",
};

/** What Forge never offers to clear. */
function AlwaysKept({ areas }: { areas: StoreAreaView[] }) {
  return (
    <section className="card p-5" aria-label="Not cleared here">
      <h2 className="flex items-center gap-2 text-base font-semibold">
        <Lock className="size-4 text-muted" />
        Not cleared here
      </h2>
      <ul className="mt-3 space-y-3">
        {areas.map((a) => (
          <li key={a.area} className="flex items-start gap-2.5">
            <span aria-hidden className="mt-1 size-2.5 shrink-0 rounded-[3px]" style={{ background: colorOf(a.area) }} />
            <span className="min-w-0 grow">
              <span className="block font-medium">{LABEL[a.area]}</span>
              <span className="block text-xs text-muted">{a.keep_days === null ? KEPT[a.area] : `Kept as evidence for ${a.keep_days} days`}</span>
            </span>
            <span className="shrink-0 tabular-nums">{bytes(a.bytes)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Every table with its rows and size, closed until somebody wants to know. */
function Tables({ view }: { view: DataStoreView }) {
  const [open, setOpen] = useState(false);
  const tables = view.areas.flatMap((a) => a.tables.map((t) => ({ ...t, area: a.area }))).sort((a, b) => b.bytes - a.bytes);
  return (
    <section className="card overflow-hidden">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex w-full items-center gap-2 px-5 py-3 text-left font-medium hover:bg-panel-2">
        <ChevronRight className={`size-4 text-muted transition ${open ? "rotate-90" : ""}`} />
        {tables.length} tables
      </button>
      {open && (
        <div className="max-h-[420px] overflow-auto border-t border-line">
          <table className="w-full text-xs">
            <thead className="sticky top-0 bg-panel-2 text-left text-muted">
              <tr>
                <th className="px-5 py-1.5 font-medium">Table</th>
                <th className="hidden px-3 py-1.5 font-medium sm:table-cell">Data</th>
                <th className="px-3 py-1.5 text-right font-medium">Rows</th>
                <th className="px-5 py-1.5 text-right font-medium">Size</th>
              </tr>
            </thead>
            <tbody>
              {tables.map((t) => (
                <tr key={t.name} className="border-t border-line">
                  <td className="px-5 py-1.5 font-mono break-all">{t.name}</td>
                  <td className="hidden px-3 py-1.5 text-muted sm:table-cell">{LABEL[t.area]}</td>
                  <td className="px-3 py-1.5 text-right tabular-nums">
                    {view.rows_estimated && t.rows > 0 ? "≈ " : ""}
                    {t.rows.toLocaleString("en-US")}
                  </td>
                  <td className="px-5 py-1.5 text-right whitespace-nowrap tabular-nums">{bytes(t.bytes)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

/** What fills the database, and clearing old history from it. */
export function DataStorePanel({ view, refreshing }: { view: DataStoreView; refreshing: boolean }) {
  return (
    <div className="ds space-y-4">
      <StorageBar view={view} refreshing={refreshing} />
      <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_320px]">
        <CleanUp view={view} />
        <AlwaysKept areas={inOrder(view).filter((a) => !isClearable(a))} />
      </div>
      <Tables view={view} />
    </div>
  );
}
