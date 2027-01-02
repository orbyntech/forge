import { Download, FileSpreadsheet, FileText, Loader2, Package } from "lucide-react";
import { useState } from "react";

import { type LogExportFormat, type LogTarget, useExportLogs } from "../../api/analyticsQueries";
import { errorText, useToast } from "../../app/toast";
import { IconButton } from "../ui";
import { Pop } from "../ui/forge";

const FORMATS: { id: LogExportFormat; icon: typeof Download; label: string; hint: string }[] = [
  { id: "txt", icon: FileText, label: "Text (.txt)", hint: "Time, level and message, to read or grep" },
  { id: "tsv", icon: FileSpreadsheet, label: "Tab-separated (.tsv)", hint: "Every column, for a spreadsheet or script" },
  { id: "parquet", icon: Package, label: "Parquet (.parquet)", hint: "Every column, compressed: the smallest file" },
];

/** `forge-logs-<name>-<date>`, in characters every file system takes. */
const fileName = (name: string) => `forge-logs-${name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-")}-${new Date().toISOString().slice(0, 10)}`;

/** An icon button that offers the file formats and downloads the logs of `target`. */
export function ExportLogs({ target, name, className }: { target?: LogTarget; name: string; className?: string }) {
  const [open, setOpen] = useState(false);
  const run = useExportLogs();
  const toast = useToast();
  const pick = (format: LogExportFormat) => {
    if (!target) return;
    setOpen(false);
    run.mutate({ target, format, name: fileName(name) }, { onError: (e) => toast(errorText(e), "error") });
  };
  return (
    <Pop
      width={300}
      align="end"
      open={open}
      onOpenChange={setOpen}
      trigger={
        <IconButton label={`Export the logs of ${name}`} className={className} disabled={!target || run.isPending}>
          {run.isPending ? <Loader2 className="size-4 animate-spin" /> : <Download className="size-4" />}
        </IconButton>
      }
    >
      <div className="menu">
        {FORMATS.map((f) => (
          <button key={f.id} type="button" onClick={() => pick(f.id)}>
            <f.icon className="size-4 shrink-0" />
            <span>
              {f.label}
              <span className="block text-2xs text-faint">{f.hint}</span>
            </span>
          </button>
        ))}
      </div>
    </Pop>
  );
}
