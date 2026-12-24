import { RefreshCw } from "lucide-react";

import { type StorageKind, type StorageTable, useAnalyticsStorage, useRefreshStorage } from "../../api/analyticsQueries";
import { ago, bytes, IconButton, Meter, time } from "../ui";
import { type Column, DataTable } from "../ui/datatable";

const GROUP: Record<StorageKind, string> = {
  logs: "Logs",
  metrics: "Per-minute metrics",
  processes: "Top processes",
  rollups: "Hourly history",
};

interface Row extends StorageTable {
  group: string;
  /** Its own size, or that of the files it shares. */
  size: number;
  /** Tables in the same files; empty when the size is its own. */
  shares: string[];
  files: number;
}

/** Size and row counts of the analytics store, one row per table. `onOpen` puts a query on a table in the editor. */
export function StoragePanel({ onOpen }: { onOpen: (t: StorageTable) => void }) {
  const q = useAnalyticsStorage();
  const refresh = useRefreshStorage();
  const groups = q.data?.groups ?? [];
  const total = groups.reduce((n, g) => n + g.bytes, 0);
  const unit = q.data?.dialect === "duckdb" ? "files" : "parts";
  const rows = groups.flatMap((g) =>
    g.tables.map(
      (t): Row => ({
        ...t,
        group: GROUP[g.kind],
        size: t.bytes ?? g.bytes,
        shares: t.bytes === null ? g.tables.filter((x) => x.name !== t.name).map((x) => x.name) : [],
        files: g.files,
      }),
    ),
  );
  const count = rows.reduce((n, t) => n + t.rows, 0);

  const columns: Column<Row>[] = [
    {
      id: "table",
      header: "Table",
      sort: (t) => t.name,
      cell: (t) => (
        <span className="flex items-baseline gap-2 whitespace-nowrap">
          <button type="button" className="font-mono text-2xs text-accent hover:underline" title={`Query ${t.name}`} onClick={() => onOpen(t)}>
            {t.name}
          </button>
          <span className="text-2xs text-faint">{t.group}</span>
        </span>
      ),
    },
    { id: "rows", header: "Rows", right: true, sort: (t) => t.rows, cell: (t) => <span className="font-mono text-2xs tabular-nums">{t.rows.toLocaleString()}</span> },
    {
      id: "oldest",
      header: "Oldest",
      right: true,
      sort: (t) => t.oldest ?? 0,
      cell: (t) => (
        <span className="whitespace-nowrap text-muted" title={t.oldest === null ? undefined : `${time(t.oldest)} to ${time(t.newest)}`}>
          {t.oldest === null ? "—" : ago(t.oldest)}
        </span>
      ),
    },
    {
      id: "size",
      header: "Size",
      right: true,
      sort: (t) => t.size,
      cell: (t) => (
        <span
          className="flex items-center gap-2 font-mono text-2xs whitespace-nowrap tabular-nums"
          title={`${t.files.toLocaleString()} ${unit}${t.shares.length ? `, shared with ${t.shares.join(", ")}` : ""}`}
        >
          <span className="min-w-14">{bytes(t.size)}</span>
          <Meter value={total ? (t.size / total) * 100 : 0} className="hidden h-1 w-12 2xl:block" role="img" aria-label={`${t.name}: share of the store`} />
          {t.shares.length > 0 && <span className="font-sans text-faint">shared</span>}
        </span>
      ),
    },
  ];

  return (
    <DataTable
      title="Storage"
      sub={q.data ? `${bytes(total)} on disk · ${count.toLocaleString()} rows · read ${ago(q.dataUpdatedAt)}` : "What the analytics store holds."}
      aside={
        <IconButton label="Refresh the storage figures" onClick={refresh} disabled={q.isFetching}>
          <RefreshCw className={`size-4 ${q.isFetching ? "animate-spin" : ""}`} />
        </IconButton>
      }
      rows={rows}
      rowKey={(t) => t.name}
      columns={columns}
      text={(t) => `${t.name} ${t.group}`}
      placeholder="Search tables…"
      facets={[{ label: "Data", get: (t) => t.group }]}
      noun="tables"
      dense
      loading={q.isPending}
      error={q.error}
      storageKey="analytics-storage"
    />
  );
}
