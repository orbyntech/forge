// Saves the events the page's filters select as a file.
import { Download } from "lucide-react";
import { useState } from "react";

import { type LogFilter, logExportHref, MAX_EXPORT_EVENTS } from "../../api/logs";
import { Pop } from "../ui/forge";

const FORMATS = [
  { id: "csv", title: "CSV", sub: "For a spreadsheet. Properties are one column of JSON." },
  { id: "ndjson", title: "JSON lines", sub: "One event per line with every field, for scripts." },
] as const;

/** `disabled` says why there is nothing to export. */
export function ExportMenu({ filter, disabled }: { filter: LogFilter; disabled?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <Pop
      width={290}
      align="end"
      open={open}
      onOpenChange={setOpen}
      trigger={
        <button type="button" className="fbtn" disabled={!!disabled} title={disabled ?? "Save the matching events as a file"}>
          <Download className="i" />
          <span>Export</span>
        </button>
      }
    >
      <div className="xpick">
        {FORMATS.map((f) => (
          // The link is made when the menu opens, so "last hour" ends now.
          <a key={f.id} href={logExportHref(filter, f.id)} download onClick={() => setOpen(false)}>
            <b>{f.title}</b>
            <span>{f.sub}</span>
          </a>
        ))}
        <p>Every event that matches the filters, newest first, up to {new Intl.NumberFormat().format(MAX_EXPORT_EVENTS)}.</p>
      </div>
    </Pop>
  );
}
