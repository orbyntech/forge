import { Loader2, X } from "lucide-react";

import { queueSummary, type useUploadQueue } from "./UploadDialog";

/** Toolbar chip while uploads run or failed; reopens the upload dialog. */
export function UploadIndicator({ queue, onOpen }: { queue: ReturnType<typeof useUploadQueue>; onOpen: () => void }) {
  const { pending, failed, pct } = queueSummary(queue.items);
  if (!pending && !failed) return null;
  return (
    <button
      type="button"
      onClick={onOpen}
      title="Show uploads"
      className={`inline-flex h-7 items-center gap-1.5 rounded-md border px-2 font-mono text-[11px] tabular-nums transition hover:bg-panel-2 focus-visible:ring-2 focus-visible:ring-accent/50 focus-visible:outline-none ${failed && !pending ? "border-bad text-bad" : "border-line text-muted"}`}
    >
      {pending ? <Loader2 className="size-3.5 animate-spin text-accent" /> : <X className="size-3.5" />}
      {pending ? `${pending} uploading · ${pct}%` : ""}
      {failed ? `${pending ? " · " : ""}${failed} failed` : ""}
    </button>
  );
}
