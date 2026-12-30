import { Database, HardDrive, Loader2, PackageOpen, RefreshCw, Rows3 } from "lucide-react";
import { useState } from "react";

import { type DataStoreView, type StoreAreaView, type StoreHistory, useCompactDataStore, useRefreshDataStore } from "../../api/datastore";
import { errorText, useToast } from "../../app/toast";
import { ago, bytes, Confirm, IconButton, Meter } from "../ui";
import { type Column, DataTable } from "../ui/datatable";
import { Kpi } from "../ui/forge";
import { AREAS, keptText } from "./areas";
import { ClearHistoryDialog } from "./ClearHistoryDialog";

const MIB = 1024 * 1024;

interface TableRow {
  name: string;
  area: string;
  rows: number;
  bytes: number;
}

function SizeCell({ size, total, of }: { size: number; total: number; of: string }) {
  return (
    <span className="flex items-center gap-2 font-mono text-2xs whitespace-nowrap tabular-nums">
      <span className="min-w-14">{bytes(size)}</span>
      <Meter value={total ? (size / total) * 100 : 0} className="hidden h-1 w-16 lg:block" role="img" aria-label={`${of}: share of the data`} />
    </span>
  );
}

const Count = ({ n, about }: { n: number; about: boolean }) => (
  <span className="font-mono text-2xs tabular-nums">
    {about && n > 0 ? "≈ " : ""}
    {n.toLocaleString()}
  </span>
);

/** Asks before the free room inside the file goes back to the disk. */
function Compact({ view }: { view: DataStoreView }) {
  const [open, setOpen] = useState(false);
  const compact = useCompactDataStore();
  const toast = useToast();
  const free = view.free_bytes ?? 0;
  const why = !view.can_compact
    ? "Too large to compact while Forge runs: stop Forge and run `forge-server db compact`"
    : free < MIB
      ? "Less than 1 MiB is free inside the file"
      : undefined;
  return (
    <>
      <button type="button" className="btn sm" disabled={!!why} title={why} onClick={() => setOpen(true)}>
        <PackageOpen className="i" />
        Compact…
      </button>
      <Confirm
        open={open}
        onOpenChange={(o) => !compact.isPending && setOpen(o)}
        title="Compact the database?"
        body={`About ${bytes(free)} goes back to the disk. Forge writes the file anew, which takes a few seconds; changes wait until it is done. The disk needs room for two more copies of the data meanwhile.`}
        confirmLabel="Compact"
        confirmVariant="primary"
        busy={compact.isPending}
        onConfirm={() =>
          compact.mutate(undefined, {
            onSuccess: (r) => {
              toast(`Compacted from ${bytes(r.before_bytes)} to ${bytes(r.after_bytes)}`);
              setOpen(false);
            },
            onError: (e) => toast(errorText(e), "error"),
          })
        }
      />
    </>
  );
}

/** The engine, its size, and what the tables hold; `canEdit` adds clearing and compacting. */
export function DataStorePanel({ view, canEdit, refreshing }: { view: DataStoreView; canEdit: boolean; refreshing: boolean }) {
  const [clearing, setClearing] = useState<StoreAreaView | null>(null);
  const refresh = useRefreshDataStore();
  const sqlite = view.engine === "sqlite";
  const rows = view.areas.reduce((n, a) => n + a.rows, 0);
  const total = view.areas.reduce((n, a) => n + a.bytes, 0);
  const tables = view.areas.flatMap((a) => a.tables.map((t): TableRow => ({ ...t, area: AREAS[a.area].label })));

  const areaColumns: Column<StoreAreaView>[] = [
    {
      id: "data",
      header: "Data",
      sort: (a) => AREAS[a.area].label,
      cell: (a) => (
        <span className="flex min-w-0 flex-col">
          <span className="font-medium">{AREAS[a.area].label}</span>
          <span className="text-2xs text-muted">{AREAS[a.area].about}</span>
        </span>
      ),
    },
    { id: "rows", header: "Rows", right: true, desc: true, sort: (a) => a.rows, cell: (a) => <Count n={a.rows} about={view.rows_estimated} /> },
    { id: "size", header: "Size", right: true, desc: true, sort: (a) => a.bytes, cell: (a) => <SizeCell size={a.bytes} total={total} of={AREAS[a.area].label} /> },
    {
      id: "kept",
      header: "Kept",
      cell: (a) => (
        <span className="whitespace-nowrap text-muted" title={a.keep_days === null ? undefined : "Forge deletes older entries by itself"}>
          {keptText(a)}
        </span>
      ),
    },
    {
      id: "actions",
      header: "",
      label: "Clear",
      right: true,
      cell: (a) =>
        canEdit && a.clear_min_days !== null ? (
          <button type="button" className="btn sm" onClick={() => setClearing(a)} disabled={a.rows === 0}>
            Clear…
          </button>
        ) : null,
    },
  ];

  const tableColumns: Column<TableRow>[] = [
    { id: "table", header: "Table", sort: (t) => t.name, cell: (t) => <span className="font-mono text-2xs">{t.name}</span> },
    { id: "area", header: "Data", sort: (t) => t.area, cell: (t) => <span className="text-muted">{t.area}</span> },
    { id: "rows", header: "Rows", right: true, desc: true, sort: (t) => t.rows, cell: (t) => <Count n={t.rows} about={view.rows_estimated} /> },
    { id: "size", header: "Size", right: true, desc: true, sort: (t) => t.bytes, cell: (t) => <SizeCell size={t.bytes} total={total} of={t.name} /> },
  ];

  return (
    <>
      <div className="grid g4 mb">
        <Kpi label="Engine" value={sqlite ? "SQLite" : "PostgreSQL"} sub={`version ${view.version}`} icon={<Database className="i" />} />
        <Kpi
          label="Size"
          value={bytes(view.size_bytes)}
          sub={view.wal_bytes === null ? "the whole database" : `and ${bytes(view.wal_bytes)} write-ahead log`}
          icon={<HardDrive className="i" />}
        />
        <Kpi label="Rows" value={`${view.rows_estimated ? "≈ " : ""}${rows.toLocaleString()}`} sub={`in ${tables.length} tables`} icon={<Rows3 className="i" />} />
        {view.free_bytes !== null ? (
          <Kpi label="Free room" value={bytes(view.free_bytes)} sub="in the file; new data fills it first" icon={<PackageOpen className="i" />} />
        ) : (
          <Kpi label="Free room" value="Automatic" sub="PostgreSQL reuses it by itself" icon={<PackageOpen className="i" />} />
        )}
      </div>
      <div className="space-y-4">
        <DataTable
          title="What it holds"
          sub={`Read ${ago(view.read_at)}. Logs and metrics are in the analytics store, not here.`}
          aside={
            <span className="flex items-center gap-2">
              {canEdit && sqlite && <Compact view={view} />}
              <IconButton label="Read the figures again" onClick={refresh} disabled={refreshing}>
                {refreshing ? <Loader2 className="size-4 animate-spin" /> : <RefreshCw className="size-4" />}
              </IconButton>
            </span>
          }
          rows={view.areas}
          rowKey={(a) => a.area}
          columns={areaColumns}
          noun="kinds of data"
          storageKey="datastore-areas"
        />
        <DataTable
          title="Tables"
          sub="Sizes include the indexes."
          rows={tables}
          rowKey={(t) => t.name}
          columns={tableColumns}
          text={(t) => `${t.name} ${t.area}`}
          placeholder="Search tables…"
          facets={[{ label: "Data", get: (t) => t.area }]}
          noun="tables"
          dense
          storageKey="datastore-tables"
        />
      </div>
      {clearing && clearing.clear_min_days !== null && (
        <ClearHistoryDialog what={clearing.area as StoreHistory} minDays={clearing.clear_min_days} sqlite={sqlite} onClose={() => setClearing(null)} />
      )}
    </>
  );
}
