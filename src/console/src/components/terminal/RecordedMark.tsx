import { CircleDot } from "lucide-react";

import type { PaneStatus } from "./paneTypes";

const SCREEN = "What the screen shows is kept as a recording. Typed keys are not.";
const COMMANDS = "Commands run in this terminal are kept in the command log, with secrets masked. Auditors and administrators can read it.";

/** Tells the person at an open terminal that its screen (D-337) or its commands (D-325) are kept. */
export function RecordedMark({ status }: { status: PaneStatus | undefined }) {
  if (status?.state !== "ready" || !(status.recording || status.recorded)) return null;
  const { recording, recorded } = status;
  return (
    <span className={`inline-flex shrink-0 items-center gap-1 whitespace-nowrap ${recording ? "text-muted" : "text-warn"}`} title={[recording && SCREEN, recorded && COMMANDS].filter(Boolean).join(" ")}>
      <CircleDot aria-hidden className={`size-3 ${recording ? "text-bad" : ""}`} />
      {recording ? "Recorded" : "Commands are recorded"}
    </span>
  );
}

/** The same in the tab of a session, which is in sight when the status line is not: on a phone, or with the panel collapsed. */
export function RecordedDot({ status }: { status: PaneStatus | undefined }) {
  if (status?.state !== "ready" || !status.recording) return null;
  return (
    <span role="img" aria-label="Recorded" title={`Recorded. ${SCREEN}`} className="shrink-0">
      <CircleDot aria-hidden className="size-3 text-bad" />
    </span>
  );
}
