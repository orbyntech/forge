import { CircleDot } from "lucide-react";

import type { PaneStatus } from "./TerminalPane";

/** Tells the person at an open terminal that its commands go to the command log (D-325). */
export function RecordedMark({ status }: { status: PaneStatus | undefined }) {
  if (status?.state !== "ready" || !status.recorded) return null;
  return (
    <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap text-warn" title="Commands run in this terminal are kept in the command log, with secrets masked. Auditors and administrators can read it.">
      <CircleDot aria-hidden className="size-3" />
      Commands are recorded
    </span>
  );
}
