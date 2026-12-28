// The line over a terminal: when it ends, or why it ended.
import { Clock, X } from "lucide-react";

import { time } from "../ui";
import { endsAtText } from "./accountChoice";
import type { Notice } from "./paneTypes";

export function PaneNotice({ notice, onAsk, onHide }: { notice: Notice; onAsk: () => void; onHide: () => void }) {
  return (
    <div role="status" className="flex shrink-0 items-center gap-2 border-b border-line bg-warn-soft px-3 py-1 text-xs text-warn">
      <Clock aria-hidden className="size-3.5 shrink-0" />
      <span className="min-w-0 flex-1">
        {notice.message}
        {notice.endsAt && (
          <span className="opacity-80" title={time(notice.endsAt)}>
            {" "}
            Ends {endsAtText(notice.endsAt, Date.now())}.
          </span>
        )}
      </span>
      {notice.extend && (
        <button type="button" className="shrink-0 rounded font-medium underline underline-offset-2 hover:text-fg focus-visible:outline-2 focus-visible:outline-accent" onClick={onAsk}>
          Ask for more time
        </button>
      )}
      <button type="button" aria-label="Hide this notice" title="Hide" className="grid size-5 shrink-0 place-items-center rounded hover:bg-panel focus-visible:outline-2 focus-visible:outline-accent" onClick={onHide}>
        <X className="size-3.5" />
      </button>
    </div>
  );
}
