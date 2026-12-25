import { Braces, ChevronDown, Copy, Download, FileSpreadsheet, FileText, X } from "lucide-react";
import { useMemo, useState } from "react";

import type { SqlOutcome } from "../../api/analyticsQueries";
import { useToast } from "../../app/toast";
import { COPY_BLOCKED, copyText } from "../../lib/clipboard";
import { downloadText } from "../../lib/download";
import { type GridData, type GridFormat, type GridRange, boundsOf, gridText, sliceGrid } from "../../lib/resultGrid";
import { Button, IconButton, PointerMenu, Switch, duration } from "../ui";
import { Pop } from "../ui/forge";
import { ResultGrid } from "./ResultGrid";

const FORMATS: { id: GridFormat; icon: typeof Copy; label: string; hint: string; type: string }[] = [
  { id: "csv", icon: FileSpreadsheet, label: "CSV", hint: "For Excel, Sheets and scripts", type: "text/csv" },
  { id: "txt", icon: FileText, label: "Text", hint: "Tab-separated; pastes into cells", type: "text/plain" },
  { id: "json", icon: Braces, label: "JSON", hint: "One object per row", type: "application/json" },
];

const count = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

/** What a statement did, with a way to close it again. */
export function SqlResult({ outcome, ms, onClear }: { outcome: SqlOutcome; ms: number; onClear: () => void }) {
  if (outcome.kind === "rows") return <Rows outcome={outcome} ms={ms} onClear={onClear} />;

  const n = count(outcome.rows, "row");
  return (
    <div className="flex items-center gap-2 border-t border-line px-4 py-1.5 text-sm-dense" role="status">
      <span className="grow">
        {outcome.kind === "deleted" ? `Deleted ${n} from ` : `${outcome.rows ? n : "No rows"} match in `}
        <code className="font-mono text-xs">{outcome.table}</code>. <span className="text-muted">{duration(ms)}</span>
      </span>
      <IconButton label="Clear the result" onClick={onClear}>
        <X className="size-4" />
      </IconButton>
    </div>
  );
}

function Rows({ outcome, ms, onClear }: { outcome: Extract<SqlOutcome, { kind: "rows" }>; ms: number; onClear: () => void }) {
  const toast = useToast();
  const [range, setRange] = useState<GridRange | null>(null);
  const [names, setNames] = useState(true);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const data = useMemo<GridData>(() => ({ columns: outcome.columns.map((c) => c.name), rows: outcome.rows }), [outcome]);
  const kinds = useMemo(() => outcome.columns.map((c) => c.kind), [outcome]);
  const b = range && boundsOf(range);
  const rows = b ? b.bottom - b.top + 1 : data.rows.length;
  const cols = b ? b.right - b.left + 1 : data.columns.length;
  const single = !!b && rows === 1 && cols === 1;
  const part = () => (b ? sliceGrid(data, b) : data);
  const what = !b ? count(rows, "row") : single ? "1 cell" : `${rows.toLocaleString()} × ${cols} cells`;

  const copy = async (format: GridFormat, header = names) => {
    // One cell is copied as it is, without a name or quotes.
    const text = single && format === "txt" ? (part().rows[0]?.[0] ?? "") : gridText(part(), format, header);
    const ok = await copyText(text);
    toast(ok ? `Copied ${what}${single && format === "txt" ? "" : ` as ${FORMATS.find((f) => f.id === format)?.label}`}` : COPY_BLOCKED, ok ? undefined : "error");
  };

  const save = (format: GridFormat) => {
    const f = FORMATS.find((x) => x.id === format)!;
    // Excel takes a CSV file for UTF-8 only when it starts with this mark.
    const text = (format === "csv" ? "\ufeff" : "") + gridText(part(), format, names);
    downloadText(`forge-query-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.${format}`, text, f.type);
  };

  const at = range?.to;
  const value = at && data.rows[at.row]?.[at.col];

  return (
    <div className="border-t border-line">
      <div className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-1.5">
        <p className="grow text-xs text-muted" role="status">
          {count(data.rows.length, "row")} · {duration(ms)}
          {outcome.truncated && <span className="text-warn"> · there are more; add a condition or a LIMIT</span>}
          {b && <span className="font-medium text-accent"> · {what} selected</span>}
        </p>
        {data.rows.length > 0 && (
          <>
            <FormatMenu icon={Copy} label={b ? "Copy selection" : "Copy all"} title={`Copy ${what} as`} names={names} onNames={setNames} onPick={(f) => void copy(f)} />
            <FormatMenu icon={Download} label={b ? "Export selection" : "Export all"} title={`Export ${what} as`} names={names} onNames={setNames} onPick={save} />
          </>
        )}
        <Button variant="ghost" onClick={onClear} title="Close this result. The query stays in the editor.">
          <X className="size-4" /> Clear
        </Button>
      </div>
      {data.rows.length > 0 && data.columns.length > 0 && (
        <>
          <ResultGrid data={data} kinds={kinds} range={range} onRange={setRange} onCopy={() => void copy("txt", false)} onMenu={setMenu} />
          <div className="rgrid-value">
            {at ? (
              <>
                <b>
                  {data.columns[at.col]} · row {at.row + 1}
                </b>
                <pre tabIndex={0}>{value ?? <i>NULL</i>}</pre>
              </>
            ) : (
              <span className="faint">Click a cell, a row number or a column name to select; drag or hold Shift for more. Ctrl+C copies.</span>
            )}
          </div>
        </>
      )}
      <PointerMenu
        menu={
          menu && {
            ...menu,
            label: "Selection",
            actions: [
              ...FORMATS.map((f) => ({ label: `Copy as ${f.label}`, onSelect: () => void copy(f.id) })),
              ...FORMATS.map((f) => ({ label: `Export as ${f.label}`, onSelect: () => save(f.id) })),
              { label: "Clear selection", hidden: !b, onSelect: () => setRange(null) },
            ],
          }
        }
        onClose={() => setMenu(null)}
      />
    </div>
  );
}

function FormatMenu({ icon: Icon, label, title, names, onNames, onPick }: { icon: typeof Copy; label: string; title: string; names: boolean; onNames: (v: boolean) => void; onPick: (f: GridFormat) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <Pop
      width={260}
      align="end"
      open={open}
      onOpenChange={setOpen}
      trigger={
        <Button>
          <Icon className="size-4" /> {label} <ChevronDown className="size-3.5 text-faint" />
        </Button>
      }
    >
      <div className="pop-h">
        <b>{title}</b>
      </div>
      <div className="menu">
        {FORMATS.map((f) => (
          <button
            key={f.id}
            type="button"
            onClick={() => {
              setOpen(false);
              onPick(f.id);
            }}
          >
            <f.icon className="size-4 shrink-0" />
            <span>
              {f.label}
              <span className="block text-2xs text-faint">{f.hint}</span>
            </span>
          </button>
        ))}
      </div>
      <div className="border-t border-line px-4 py-2.5">
        <Switch checked={names} onChange={onNames} label="With column names" />
      </div>
    </Pop>
  );
}
